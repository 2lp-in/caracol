//! Adaptador IPFS: a porta de backend do ADR-0003 e o backend
//! `embed` efêmero (spec §7, ADR-0005, adendo do ticket #9).
//!
//! Três camadas, na ordem do arquivo:
//!
//! - a **parte pura** — interpretação da URL, tabela de MIME,
//!   renderização da listagem e classificação de nomes; sem I/O,
//!   é a fronteira que um empacotamento WASM futuro reaproveita;
//! - a **porta de backend** (`IpfsBackend`) — o contrato em
//!   tipos do núcleo: CID e caminhos como texto, corpo como
//!   `BodyStream`. Nenhum tipo do `rust-ipfs` cruza esta porta;
//! - o **backend `embed`** (`EmbedBackend`) — o único lugar do
//!   crate que nomeia a base: um nó `rust-ipfs` por operação,
//!   repo em diretório temporário removido ao fim, corpo em
//!   fluxo por canal e prazo nomeado. Nasce, baixa e morre.

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use futures::StreamExt;
use rust_ipfs::builder::DefaultIpfsBuilder as IpfsBuilder;
use rust_ipfs::unixfs::{Entry, TraversalFailed};
use rust_ipfs::{Ipfs, IpfsPath, Multiaddr, PeerId};

use crate::core::{BodyStream, Method, Request, Response};
use crate::error::CaracolError;
use crate::port::ProtocolPort;

// ---------------------------------------------------------------------
// Parte pura
// ---------------------------------------------------------------------

/// O alvo de uma URL `ipfs://` ou `ipns://`, já interpretado:
/// a raiz (CID ou nome), os segmentos do caminho (percent-
/// decodificados) e se a URL terminava em barra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpfsTarget {
    Ipfs {
        cid: String,
        path: Vec<String>,
        trailing_slash: bool,
    },
    Ipns {
        name: String,
        path: Vec<String>,
        trailing_slash: bool,
    },
}

/// Valida um CID pelo parser puro dos multiformats — antes de
/// qualquer nó nascer (fail-fast barato).
fn validate_cid(input: &str) -> Result<(), CaracolError> {
    cid::Cid::from_str(input)
        .map(|_| ())
        .map_err(|_| CaracolError::InvalidCid {
            input: input.to_string(),
        })
}

/// Um nome IPNS é um id (endereço de chave) quando parseia como
/// CID; o resto é domínio DNSLink.
pub fn is_ipns_id(name: &str) -> bool {
    cid::Cid::from_str(name).is_ok()
}

/// Interpreta o `rest` de uma URL `ipfs://`/`ipns://`
/// (`<raiz>/<segmentos...>`). A raiz do `ipfs` é validada como
/// CID; a do `ipns` é o nome, sem validação de forma além de
/// existir.
pub fn parse_target(scheme: &str, rest: &str) -> Result<IpfsTarget, CaracolError> {
    let trailing_slash = rest.ends_with('/');
    let (root, tail) = match rest.split_once('/') {
        Some((root, tail)) => (root, tail),
        None => (rest, ""),
    };
    if root.is_empty() {
        return Err(CaracolError::InvalidUrl(rest.to_string()));
    }
    let path: Vec<String> = tail
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(decode_segment)
        .collect();
    match scheme {
        "ipfs" => {
            validate_cid(root)?;
            Ok(IpfsTarget::Ipfs {
                cid: root.to_string(),
                path,
                trailing_slash,
            })
        }
        "ipns" => Ok(IpfsTarget::Ipns {
            name: root.to_string(),
            path,
            trailing_slash,
        }),
        other => Err(CaracolError::NoAdapter {
            scheme: other.to_string(),
        }),
    }
}

/// Percent-decoding de um segmento de caminho: `%XX` com dois
/// dígitos hexadecimais vira o byte; qualquer outra sequência
/// (inclusive `%` truncado ou não-hex) fica literal — decisão
/// documentada no desenho, pra forma estranha não virar erro
/// onde o conteúdo existe.
pub fn decode_segment(segment: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = segment.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(high * 16 + low);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// O MIME de um nome de arquivo, pela extensão (sem caixa) —
/// a tabela fixa do desenho. Fora dela, `application/octet-stream`.
pub fn mime_for_name(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "html" | "htm" => "text/html",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "xml" => "application/xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "wasm" => "application/wasm",
        "gz" => "application/gzip",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// O `href` de uma entrada da listagem: o nome percent-codificado
/// (só os não-reservados passam crus) e `/` final em diretório.
fn encode_href(name: &str, is_dir: bool) -> String {
    let mut out = String::with_capacity(name.len() + 1);
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    if is_dir {
        out.push('/');
    }
    out
}

/// Renderiza a listagem de um diretório: HTML determinístico,
/// entradas ordenadas por nome, nomes escapados, o CID de cada
/// entrada no `title` do link e o tamanho quando conhecido.
pub fn render_listing(url: &str, entries: &[DirEntry]) -> Vec<u8> {
    let mut sorted: Vec<&DirEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut out = String::new();
    out.push_str("<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>Index of ");
    out.push_str(&escape_html(url));
    out.push_str("</title></head>\n<body><h1>Index of ");
    out.push_str(&escape_html(url));
    out.push_str("</h1>\n<ul>\n");
    for entry in sorted {
        let display = format!(
            "{}{}",
            escape_html(&entry.name),
            if entry.is_dir { "/" } else { "" }
        );
        out.push_str(&format!(
            "<li><a href=\"{}\" title=\"{}\">{display}</a>",
            encode_href(&entry.name, entry.is_dir),
            escape_html(&entry.cid),
        ));
        if let Some(size) = entry.size {
            out.push_str(&format!(" ({size} bytes)"));
        }
        out.push_str("</li>\n");
    }
    out.push_str("</ul>\n</body></html>\n");
    out.into_bytes()
}

// ---------------------------------------------------------------------
// A porta de backend (ADR-0003)
// ---------------------------------------------------------------------

/// Uma entrada de diretório, em tipos do núcleo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub cid: String,
    pub is_dir: bool,
    pub size: Option<u64>,
}

/// O conteúdo que um backend entrega pra um caminho: arquivo
/// em fluxo, ou a listagem crua de um diretório.
#[derive(Debug)]
pub enum BackendContent {
    File { size: Option<u64>, body: BodyStream },
    Directory { cid: String, entries: Vec<DirEntry> },
}

/// A porta de backend IPFS: dois métodos, tipos do núcleo, erro
/// nomeado. O `embed` (abaixo) e o `daemon` (ticket #10) a
/// implementam; a mesma suíte de contrato prova os dois.
pub trait IpfsBackend {
    /// Conteúdo de `/ipfs/<root>/<path...>`.
    fn fetch(&self, root: &str, path: &[String]) -> Result<BackendContent, CaracolError>;
    /// Resolve um nome IPNS (id ou domínio DNSLink) pro CID raiz.
    fn resolve_name(&self, name: &str) -> Result<String, CaracolError>;
}

// ---------------------------------------------------------------------
// O adaptador de protocolo (superfície `fetch`)
// ---------------------------------------------------------------------

/// O adaptador `ipfs`/`ipns` da porta de protocolo, genérico
/// sobre o backend: é a tradução do contrato das `*-fetch` —
/// entra URL/método/headers, saem status/headers/corpo em fluxo.
pub struct IpfsPort<B: IpfsBackend> {
    backend: B,
}

impl<B: IpfsBackend> IpfsPort<B> {
    pub fn new(backend: B) -> IpfsPort<B> {
        IpfsPort { backend }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }
}

impl<B: IpfsBackend> ProtocolPort for IpfsPort<B> {
    fn fetch(&self, request: &Request) -> Result<Response, CaracolError> {
        if request.method != Method::Get || request.body.is_some() {
            return Err(CaracolError::UnsupportedMethod {
                scheme: request.url.scheme().to_string(),
                method: request.method.as_str().to_string(),
            });
        }
        let target = parse_target(request.url.scheme(), request.url.rest())?;
        let (root, path, trailing_slash) = match target {
            IpfsTarget::Ipfs {
                cid,
                path,
                trailing_slash,
            } => (cid, path, trailing_slash),
            IpfsTarget::Ipns {
                name,
                path,
                trailing_slash,
            } => (self.backend.resolve_name(&name)?, path, trailing_slash),
        };
        match self.backend.fetch(&root, &path)? {
            BackendContent::File { size, body } => {
                let name = path.last().map(String::as_str).unwrap_or("");
                let mut headers =
                    vec![("Content-Type".to_string(), mime_for_name(name).to_string())];
                if let Some(size) = size {
                    headers.push(("Content-Length".to_string(), size.to_string()));
                }
                Ok(Response::new(200, headers, body))
            }
            BackendContent::Directory { entries, .. } => {
                if !trailing_slash {
                    // Como nos gateways: o endereço canônico do
                    // diretório termina em barra — quem segue é a
                    // política de redirects do núcleo.
                    let location = format!("{}/", request.url.as_str());
                    return Ok(Response::new(
                        301,
                        vec![("Location".to_string(), location)],
                        BodyStream::empty(),
                    ));
                }
                let body = render_listing(request.url.as_str(), &entries);
                Ok(Response::new(
                    200,
                    vec![(
                        "Content-Type".to_string(),
                        "text/html; charset=utf-8".to_string(),
                    )],
                    BodyStream::from_bytes(body, 8192),
                ))
            }
        }
    }
}

// ---------------------------------------------------------------------
// O backend `embed` (ADR-0005)
// ---------------------------------------------------------------------

/// O prazo padrão de uma operação do `embed`: cliente efêmero
/// não fica pendurado, nem na DHT fria da spec §7.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

/// Pedaços em voo entre o fio do nó e quem consome o corpo.
const CHUNK_BUFFER: usize = 8;

static SESSION_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// O backend `embed`: nó `rust-ipfs` embutido, efêmero. Cada
/// operação sobe um nó novo num repo temporário, usa e derruba
/// — nenhum estado persiste entre chamadas.
#[derive(Debug, Clone)]
pub struct EmbedBackend {
    /// Pares extras (multiaddrs em texto) discados a cada subida.
    peers: Vec<String>,
    /// Juntar-se à DHT pública na subida (produção). No modo
    /// hermético fica falso e só os `peers` são procurados.
    public_bootstrap: bool,
    /// O prazo de cada operação.
    timeout: Duration,
    /// Sob esta raiz cada operação cria (e remove) o seu
    /// diretório de trabalho com o repo temporário.
    temp_root: PathBuf,
}

impl Default for EmbedBackend {
    /// O backend de produção: DHT pública, prazo padrão, raiz
    /// temporária do sistema.
    fn default() -> EmbedBackend {
        EmbedBackend {
            peers: Vec::new(),
            public_bootstrap: true,
            timeout: DEFAULT_TIMEOUT,
            temp_root: std::env::temp_dir(),
        }
    }
}

impl EmbedBackend {
    pub fn new() -> EmbedBackend {
        EmbedBackend::default()
    }

    /// O backend hermético da bancada: sem bootstrap público,
    /// só os pares dados, com o prazo dado.
    pub fn hermetic(peers: Vec<String>, timeout: Duration) -> EmbedBackend {
        EmbedBackend {
            peers,
            public_bootstrap: false,
            timeout,
            temp_root: std::env::temp_dir(),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> EmbedBackend {
        self.timeout = timeout;
        self
    }

    pub fn with_temp_root(mut self, temp_root: PathBuf) -> EmbedBackend {
        self.temp_root = temp_root;
        self
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

/// A cabeça de um `fetch` do `embed`: o que a porta precisa pra
/// montar a resposta antes do primeiro pedaço do corpo.
enum FetchHead {
    File { size: Option<u64> },
    Directory { cid: String, entries: Vec<DirEntry> },
}

impl IpfsBackend for EmbedBackend {
    fn fetch(&self, root: &str, path: &[String]) -> Result<BackendContent, CaracolError> {
        let (head_tx, head_rx) = mpsc::channel::<Result<FetchHead, CaracolError>>();
        let (chunk_tx, chunk_rx) =
            mpsc::sync_channel::<Result<Vec<u8>, CaracolError>>(CHUNK_BUFFER);
        let config = self.clone();
        let root_owned = root.to_string();
        let path_owned = path.to_vec();
        thread::spawn(move || {
            fetch_worker(config, root_owned, path_owned, head_tx, chunk_tx);
        });
        let head = match head_rx.recv_timeout(self.timeout) {
            Ok(Ok(head)) => head,
            Ok(Err(error)) => return Err(error),
            Err(_) => {
                return Err(CaracolError::Timeout {
                    what: format!("busca em /ipfs/{root}"),
                });
            }
        };
        match head {
            FetchHead::Directory { cid, entries } => Ok(BackendContent::Directory { cid, entries }),
            FetchHead::File { size } => {
                let timeout = self.timeout;
                let iter = std::iter::from_fn(move || match chunk_rx.recv_timeout(timeout) {
                    Ok(item) => Some(item),
                    Err(mpsc::RecvTimeoutError::Timeout) => Some(Err(CaracolError::Timeout {
                        what: "corpo da busca".to_string(),
                    })),
                    Err(mpsc::RecvTimeoutError::Disconnected) => None,
                });
                Ok(BackendContent::File {
                    size,
                    body: BodyStream::from_iterator(iter),
                })
            }
        }
    }

    fn resolve_name(&self, name: &str) -> Result<String, CaracolError> {
        let (tx, rx) = mpsc::channel::<Result<String, CaracolError>>();
        let config = self.clone();
        let name_owned = name.to_string();
        thread::spawn(move || {
            resolve_worker(config, name_owned, tx);
        });
        // O fio aplica o prazo por dentro; a espera daqui tem uma
        // folga pra limpeza dele não virar um segundo prazo.
        match rx.recv_timeout(self.timeout + Duration::from_secs(10)) {
            Ok(result) => result,
            Err(_) => Err(CaracolError::Timeout {
                what: format!("resolução de {name}"),
            }),
        }
    }
}

/// Sobe o nó de uma operação: repo temporário próprio, TCP em
/// `127.0.0.1` (quem busca é quem disca), pares configurados
/// como bootstrap e discados, e a DHT pública quando o modo é
/// o de produção. Devolve o nó e o diretório a limpar.
async fn start_session(config: &EmbedBackend) -> Result<(Ipfs, PathBuf), CaracolError> {
    let session = SESSION_COUNTER.fetch_add(1, Ordering::SeqCst);
    let workdir = config
        .temp_root
        .join(format!("caracol-ipfs-{}-{session}", std::process::id()));
    std::fs::create_dir_all(&workdir).map_err(|error| CaracolError::Protocol {
        message: format!(
            "falha ao criar o repo temporário em {}: {error}",
            workdir.display()
        ),
    })?;
    let fail = |message: String| {
        let _ = std::fs::remove_dir_all(&workdir);
        CaracolError::Protocol { message }
    };
    let mut addrs: Vec<Multiaddr> = Vec::new();
    for peer in &config.peers {
        match peer.parse::<Multiaddr>() {
            Ok(addr) => addrs.push(addr),
            Err(error) => {
                return Err(fail(format!("multiaddr de par inválido ({peer}): {error}")));
            }
        }
    }
    let mut builder = IpfsBuilder::new()
        .with_default()
        .enable_tcp()
        .add_listening_addr(
            "/ip4/127.0.0.1/tcp/0"
                .parse::<Multiaddr>()
                .expect("multiaddr literal válido"),
        )
        .set_path(workdir.join("repo"));
    for addr in &addrs {
        builder = builder.add_bootstrap(addr.clone());
    }
    let ipfs = match builder.start().await {
        Ok(ipfs) => ipfs,
        Err(error) => {
            return Err(fail(format!("falha ao subir o nó embutido: {error}")));
        }
    };
    for addr in &addrs {
        // Discar é o caminho curto; se um par não atender, a DHT
        // ainda pode achá-lo — a falha nomeada é a da busca.
        let _ = ipfs.connect(addr.clone()).await;
        // O catálogo de endereços é outro balcão: é dele que o
        // bootstrap e as consultas à DHT partem (a conexão, só,
        // não cadastra o par — provado na bancada do #9).
        if let Some(rust_ipfs::Protocol::P2p(peer_id)) = addr.iter().last() {
            let _ = ipfs.add_peer((peer_id, addr.clone())).await;
        }
    }
    if config.public_bootstrap {
        let _ = ipfs.default_bootstrap().await;
    }
    // Entrar na DHT é um passo explícito da base: sem ele as
    // tabelas de rotas ficam vazias e consulta nenhuma sai do
    // lugar. A falha aqui não é nomeada — sem pares conhecidos
    // ela é imediata, e a busca em seguida erra (ou acerta)
    // pelos próprios termos.
    let _ = ipfs.bootstrap().await;
    Ok((ipfs, workdir))
}

/// Derruba o nó e remove o repo temporário: o fim de toda
/// operação do `embed`, em sucesso e em falha.
async fn end_session(ipfs: Ipfs, workdir: PathBuf) {
    ipfs.exit_daemon().await;
    let _ = std::fs::remove_dir_all(&workdir);
}

fn build_runtime() -> Result<tokio::runtime::Runtime, CaracolError> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|error| CaracolError::Protocol {
            message: format!("falha ao criar o runtime do nó embutido: {error}"),
        })
}

/// O caminho `/ipfs/<root>/<path...>` que a base entende.
fn full_path(root: &str, path: &[String]) -> String {
    let mut full = format!("/ipfs/{root}");
    for segment in path {
        full.push('/');
        full.push_str(segment);
    }
    full
}

/// O fio de um `fetch`: sobe o nó, sonda o alvo, entrega a
/// cabeça e — sendo arquivo — os pedaços, tudo sob o prazo da
/// operação; depois derruba o nó e limpa o repo.
fn fetch_worker(
    config: EmbedBackend,
    root: String,
    path: Vec<String>,
    head_tx: mpsc::Sender<Result<FetchHead, CaracolError>>,
    chunk_tx: mpsc::SyncSender<Result<Vec<u8>, CaracolError>>,
) {
    let runtime = match build_runtime() {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = head_tx.send(Err(error));
            return;
        }
    };
    runtime.block_on(async move {
        let (ipfs, workdir) = match start_session(&config).await {
            Ok(session) => session,
            Err(error) => {
                let _ = head_tx.send(Err(error));
                return;
            }
        };
        let full = full_path(&root, &path);
        let op = fetch_on_node(&ipfs, &full, &root, &head_tx, &chunk_tx);
        // O mesmo prazo por dentro: um fio abandonado por quem
        // chamou se encerra sozinho logo depois do prazo, em vez
        // de vazar pendurado na rede.
        let _ = tokio::time::timeout(config.timeout, op).await;
        end_session(ipfs, workdir).await;
    });
}

/// O miolo assíncrono do `fetch`, com o nó já de pé.
async fn fetch_on_node(
    ipfs: &Ipfs,
    full: &str,
    root: &str,
    head_tx: &mpsc::Sender<Result<FetchHead, CaracolError>>,
    chunk_tx: &mpsc::SyncSender<Result<Vec<u8>, CaracolError>>,
) {
    let probe = match probe_content(ipfs, full).await {
        Ok(probe) => probe,
        Err(error) => {
            let _ = head_tx.send(Err(error));
            return;
        }
    };
    match probe {
        Probe::Directory(entries) => {
            let _ = head_tx.send(Ok(FetchHead::Directory {
                cid: root.to_string(),
                entries,
            }));
        }
        Probe::File(size) => {
            if head_tx.send(Ok(FetchHead::File { size })).is_err() {
                return; // quem chamou desistiu: nada a fluir
            }
            stream_cat(ipfs, full, chunk_tx).await;
        }
    }
}

/// Analisa um caminho completo (`/ipfs/...`) na forma que a
/// base entende: a falha é `ERR_PROTOCOL` nomeando o caminho
/// recusado. Um só lugar pra análise — sonda e leitura do
/// corpo partilham o caminho e o erro.
fn parse_ipfs_path(full: &str) -> Result<IpfsPath, CaracolError> {
    full.parse().map_err(|error| CaracolError::Protocol {
        message: format!("caminho inválido {full}: {error}"),
    })
}

/// O que a sonda do alvo encontrou: arquivo (com tamanho) ou
/// diretório (com as entradas rasas).
enum Probe {
    File(Option<u64>),
    Directory(Vec<DirEntry>),
}

/// Sonda o caminho com o `ls` da base: a primeira entrada diz o
/// tipo do alvo (diretório raiz ou o próprio arquivo) e as
/// seguintes, sendo diretório, são as filhas.
async fn probe_content(ipfs: &Ipfs, full: &str) -> Result<Probe, CaracolError> {
    let path = parse_ipfs_path(full)?;
    let mut stream = ipfs.ls_unixfs(path);
    let mut is_dir = false;
    let mut entries: Vec<DirEntry> = Vec::new();
    let mut file_size: Option<u64> = None;
    while let Some(entry) = stream.next().await {
        match entry {
            Entry::Error { error } => return Err(map_ls_error(error, full)),
            Entry::RootDirectory { .. } => is_dir = true,
            Entry::Directory { cid, path } => entries.push(DirEntry {
                name: base_name(&path),
                cid: cid.to_string(),
                is_dir: true,
                size: None,
            }),
            Entry::File { cid, file, size } => {
                if is_dir {
                    entries.push(DirEntry {
                        name: base_name(&file),
                        cid: cid.to_string(),
                        is_dir: false,
                        size: Some(size as u64),
                    });
                } else {
                    file_size = Some(size as u64);
                }
            }
        }
    }
    if is_dir {
        Ok(Probe::Directory(entries))
    } else if let Some(size) = file_size {
        Ok(Probe::File(Some(size)))
    } else {
        Err(CaracolError::Protocol {
            message: format!("a base não devolveu conteúdo para {full}"),
        })
    }
}

/// O último componente de um caminho da base (as entradas do
/// `ls` já vêm relativas à raiz sondada; isto é a normalização
/// final do nome).
fn base_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// Entrega o corpo do arquivo pelo canal, pedaço a pedaço; um
/// erro no meio do fluxo vira um pedaço de erro, e um canal
/// fechado (quem lê desistiu) encerra a entrega em silêncio.
async fn stream_cat(
    ipfs: &Ipfs,
    full: &str,
    chunk_tx: &mpsc::SyncSender<Result<Vec<u8>, CaracolError>>,
) {
    let path = match parse_ipfs_path(full) {
        Ok(path) => path,
        Err(error) => {
            let _ = chunk_tx.send(Err(error));
            return;
        }
    };
    let mut stream = ipfs.cat_unixfs(path);
    while let Some(item) = stream.next().await {
        let mapped = item
            .map(|bytes| bytes.to_vec())
            .map_err(|error| map_cat_error(error, full));
        if chunk_tx.send(mapped).is_err() {
            return;
        }
    }
}

/// Traduz um erro do `ls` pro erro nomeado: prazo e ausência
/// têm código próprio; o resto é `ERR_PROTOCOL` com a cadeia da
/// base na mensagem.
fn map_ls_error(error: anyhow::Error, full: &str) -> CaracolError {
    let chain = format!("{error:#}").to_lowercase();
    if chain.contains("timeout") || chain.contains("deadline") {
        CaracolError::Timeout {
            what: format!("resolução de {full}"),
        }
    } else if chain.contains("not found")
        || chain.contains("no such")
        || chain.contains("no link")
        || chain.contains("not a directory")
    {
        CaracolError::NotFound {
            what: full.to_string(),
        }
    } else {
        CaracolError::Protocol {
            message: format!("falha ao sondar {full}: {error:#}"),
        }
    }
}

/// Traduz um erro do fluxo de leitura: prazo e resolução de
/// caminho têm código próprio; o resto é `ERR_PROTOCOL`.
fn map_cat_error(error: TraversalFailed, full: &str) -> CaracolError {
    match error {
        TraversalFailed::Timeout { .. } => CaracolError::Timeout {
            what: format!("leitura de {full}"),
        },
        TraversalFailed::Resolving(_) => CaracolError::NotFound {
            what: full.to_string(),
        },
        other => CaracolError::Protocol {
            message: format!("falha ao ler {full}: {other}"),
        },
    }
}

/// O fio de um `resolve_name`: sobe o nó, resolve o nome e
/// devolve o CID raiz do destino. Nome sem destino é
/// `ERR_NOT_FOUND` — a verdade acionável pra quem chamou.
fn resolve_worker(
    config: EmbedBackend,
    name: String,
    tx: mpsc::Sender<Result<String, CaracolError>>,
) {
    let runtime = match build_runtime() {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = tx.send(Err(error));
            return;
        }
    };
    runtime.block_on(async move {
        let result = async {
            let (ipfs, workdir) = start_session(&config).await?;
            let outcome = resolve_name_on_node(&ipfs, &config, &name).await;
            end_session(ipfs, workdir).await;
            outcome
        }
        .await;
        let _ = tx.send(result);
    });
}

/// Resolve um nome com o nó de pé, em dois caminhos:
///
/// - **nome que é id** (peer id): a consulta manual à DHT
///   abaixo — contorno de um defeito provado da base 0.16.0: o
///   `resolve_ipns` dela busca o registro certo na DHT, mas o
///   descarta no filtro interno (deriva o peer id dos bytes da
///   chave em base36 em vez do multihash do nome), e responde
///   "No records found" com o registro na mão. A prova e o
///   desenho estão em `docs/dev/ipfs.md`;
/// - **nome de domínio**: DNSLink pelo `resolve_ipns` da base,
///   cujo ramo de DNS não passa pelo filtro defeituoso.
async fn resolve_name_on_node(
    ipfs: &Ipfs,
    config: &EmbedBackend,
    name: &str,
) -> Result<String, CaracolError> {
    if let Ok(peer_id) = name.parse::<PeerId>() {
        return resolve_ipns_id(ipfs, config, peer_id, name).await;
    }
    let full = format!("/ipns/{name}");
    let parsed: IpfsPath = full.parse().map_err(|error| CaracolError::Protocol {
        message: format!("nome inválido {name}: {error}"),
    })?;
    match tokio::time::timeout(config.timeout, ipfs.resolve_ipns(&parsed, true)).await {
        Ok(Ok(path)) => cid_from_resolved(&path, name),
        Ok(Err(_)) => Err(CaracolError::NotFound {
            what: name.to_string(),
        }),
        Err(_) => Err(CaracolError::Timeout {
            what: format!("resolução de {name}"),
        }),
    }
}

/// O teto de saltos de uma cadeia nome → nome na resolução.
const MAX_NAME_HOPS: usize = 8;

/// Resolve um nome-id pela DHT, seguindo cadeias nome → nome
/// até um destino `/ipfs/` (o papel do `recursive` da base).
async fn resolve_ipns_id(
    ipfs: &Ipfs,
    config: &EmbedBackend,
    peer_id: PeerId,
    name: &str,
) -> Result<String, CaracolError> {
    let mut current = peer_id;
    for _ in 0..MAX_NAME_HOPS {
        let key = ipns_dht_key(&current);
        let target = fetch_ipns_record(ipfs, config, &key, current, name).await?;
        let Some(target) = target else {
            return Err(CaracolError::NotFound {
                what: name.to_string(),
            });
        };
        let path: IpfsPath = target.parse().map_err(|error| CaracolError::Protocol {
            message: format!("destino inválido pro nome {name}: {error}"),
        })?;
        let text = path.to_string();
        match text.strip_prefix("/ipns/") {
            Some(rest) => {
                let next = rest.split('/').next().unwrap_or_default();
                current = next.parse::<PeerId>().map_err(|_| CaracolError::NotFound {
                    what: name.to_string(),
                })?;
            }
            None => return cid_from_resolved(&path, name),
        }
    }
    Err(CaracolError::NotFound {
        what: name.to_string(),
    })
}

/// A chave DHT de um nome-id, na forma que a base publica e
/// consulta: `/ipns/` + o CIDv1 (codec `libp2p-key`, 0x72) do
/// multihash do peer id, em base36.
fn ipns_dht_key(peer_id: &PeerId) -> String {
    let hash = cid::multihash::Multihash::from_bytes(&peer_id.to_bytes())
        .expect("os bytes de um peer id são um multihash");
    let cid = cid::Cid::new_v1(0x72, hash);
    format!(
        "/ipns/{}",
        cid.to_string_of_base(cid::multibase::Base::Base36Lower)
            .expect("um CID se escreve em base36")
    )
}

/// Busca o registro IPNS de uma chave na DHT e devolve o
/// destino do melhor registro **válido** (assinatura e validade
/// conferidas contra o peer id do nome, como a base faria):
/// `None` quando a consulta termina sem registro válido.
async fn fetch_ipns_record(
    ipfs: &Ipfs,
    config: &EmbedBackend,
    key: &str,
    peer_id: PeerId,
    name: &str,
) -> Result<Option<String>, CaracolError> {
    let stream = ipfs
        .dht_get(key)
        .await
        .map_err(|error| CaracolError::Protocol {
            message: format!("falha ao consultar a DHT pelo nome {name}: {error}"),
        })?;
    let records = match tokio::time::timeout(config.timeout, stream.collect::<Vec<_>>()).await {
        Ok(records) => records,
        Err(_) => {
            return Err(CaracolError::Timeout {
                what: format!("resolução de {name}"),
            });
        }
    };
    let mut best: Option<rust_ipns::Record> = None;
    for record in records {
        let Ok(decoded) = rust_ipns::Record::decode(&record.value) else {
            continue;
        };
        if decoded.verify(peer_id).is_err() {
            continue;
        }
        let is_better = match &best {
            None => true,
            Some(current) => matches!(decoded.compare(current), Ok(std::cmp::Ordering::Greater)),
        };
        if is_better {
            best = Some(decoded);
        }
    }
    match best {
        None => Ok(None),
        Some(record) => {
            let data = record.data().map_err(|error| CaracolError::Protocol {
                message: format!("registro inválido pro nome {name}: {error}"),
            })?;
            Ok(Some(String::from_utf8_lossy(data.value()).into_owned()))
        }
    }
}

/// Extrai o CID raiz de um caminho resolvido (`/ipfs/<cid>/...`);
/// um destino que não é `/ipfs/` é nome sem destino.
fn cid_from_resolved(resolved: &IpfsPath, name: &str) -> Result<String, CaracolError> {
    let text = resolved.to_string();
    let rest = text
        .strip_prefix("/ipfs/")
        .ok_or_else(|| CaracolError::NotFound {
            what: name.to_string(),
        })?;
    let cid = rest.split('/').next().unwrap_or_default();
    if cid.is_empty() {
        return Err(CaracolError::NotFound {
            what: name.to_string(),
        });
    }
    validate_cid(cid)?;
    Ok(cid.to_string())
}

#[cfg(test)]
mod tests {
    use super::map_ls_error;

    /// A classificação do erro do `ls` olha as alternativas uma
    /// a uma: cada texto basta sozinho pro seu código. (Provas da
    /// mutação complementar do #9: trocar o `||` por `&&` nos
    /// dois grupos de `map_ls_error` passava, porque a bancada
    /// real só produz as cadeias que a base monta — nunca uma
    /// alternativa isolada de propósito, como aqui.)
    #[test]
    fn map_ls_error_cada_alternativa_sozinha() {
        for message in ["request timeout", "deadline exceeded"] {
            let error = map_ls_error(anyhow::Error::msg(message), "/ipfs/CID");
            assert_eq!(error.code(), "ERR_TIMEOUT", "{message}");
        }

        for message in [
            "file not found",
            "no such file or directory",
            "no link named \"x\"",
            "not a directory",
        ] {
            let error = map_ls_error(anyhow::Error::msg(message), "/ipfs/CID");
            assert_eq!(error.code(), "ERR_NOT_FOUND", "{message}");
        }

        let other = map_ls_error(anyhow::Error::msg("connection reset"), "/ipfs/CID");
        assert_eq!(other.code(), "ERR_PROTOCOL");
    }
}
