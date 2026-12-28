//! Adaptador Gemini: leitura sobre TLS direto (spec §6).
//!
//! O pedido é a URL crua + CRLF; a linha de status decide o
//! desfecho pela tabela do desenho (`docs/dev/gemini.md`): 20
//! entrega o corpo em fluxo, 30/31 devolvem o alvo resolvido pra
//! política do núcleo, 10/11 são `ERR_INPUT_REQUIRED`, 40–59 são
//! erro com o META do servidor, 60–69 são a recusa explícita de
//! certificado de cliente. Gemtext sai cru — quem renderiza é o
//! Agregore.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, aws_lc_rs, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, Error as RustlsError, SignatureScheme,
    StreamOwned,
};

use crate::core::{BodyStream, Method, Request, Response, Url};
use crate::error::CaracolError;
use crate::port::ProtocolPort;
use crate::tofu::{Decision, Store, decide, default_store_path, fingerprint_hex, store_key};

/// Porta padrão do Gemini.
pub const DEFAULT_PORT: u16 = 1965;

/// Timeout de conectar, ler e escrever: cliente efêmero não fica
/// pendurado (spec §2).
const TIMEOUT: Duration = Duration::from_secs(30);

/// Teto da linha de status em bytes: 2 dígitos + espaço + 1024
/// de META (o teto do protocolo) + CRLF.
const MAX_STATUS_LINE: usize = 1029;

/// Tamanho dos pedaços do corpo em fluxo.
const BODY_CHUNK: usize = 16 * 1024;

type TlsStream = StreamOwned<ClientConnection, TcpStream>;

/// O adaptador `gemini` da porta de protocolo.
#[derive(Debug)]
pub struct GeminiPort {
    store_path: PathBuf,
    accept_cert: bool,
}

impl Default for GeminiPort {
    fn default() -> Self {
        GeminiPort::new()
    }
}

impl GeminiPort {
    /// O adaptador com a store TOFU padrão (XDG) e sem aceite
    /// pontual de certificado trocado.
    pub fn new() -> GeminiPort {
        GeminiPort::with_tofu_store(default_store_path(), false)
    }

    /// O adaptador com a store TOFU no caminho dado e o aceite
    /// pontual ligado ou não (`--accept-cert` da CLI; os testes
    /// apontam a store pra um diretório temporário).
    pub fn with_tofu_store(store_path: PathBuf, accept_cert: bool) -> GeminiPort {
        GeminiPort {
            store_path,
            accept_cert,
        }
    }

    fn connect(&self, url: &Url, host: &str, port: u16) -> Result<TlsStream, CaracolError> {
        let server_name = ServerName::try_from(host)
            .map_err(|_| CaracolError::InvalidUrl(url.as_str().to_string()))?
            .to_owned();
        let addrs: Vec<SocketAddr> = (host, port)
            .to_socket_addrs()
            .map_err(|error| CaracolError::Protocol {
                message: format!("falha ao resolver {host}: {error}"),
            })?
            .collect();
        let mut tcp: Option<TcpStream> = None;
        let mut failure = "nenhum endereço resolvido".to_string();
        for addr in &addrs {
            match TcpStream::connect_timeout(addr, TIMEOUT) {
                Ok(stream) => {
                    tcp = Some(stream);
                    break;
                }
                Err(error) => failure = error.to_string(),
            }
        }
        let mut tcp = tcp.ok_or_else(|| CaracolError::Protocol {
            message: format!("falha ao conectar em {host}:{port}: {failure}"),
        })?;
        let _ = tcp.set_read_timeout(Some(TIMEOUT));
        let _ = tcp.set_write_timeout(Some(TIMEOUT));
        let key = store_key(host, port);
        let slot = Arc::new(Mutex::new(TofuSlot::Pending));
        let config = client_config(
            key.clone(),
            Arc::clone(&slot),
            self.store_path.clone(),
            self.accept_cert,
        );
        let mut conn =
            ClientConnection::new(config, server_name).map_err(|error| CaracolError::Protocol {
                message: format!("falha ao abrir a sessão TLS: {error}"),
            })?;
        // Handshake ansioso: ele se completa (ou quebra) aqui,
        // antes de qualquer byte do pedido — é o que permite
        // pinar só depois de um handshake bom e traduzir a
        // recusa da TOFU no erro nomeado.
        if let Err(error) = conn.complete_io(&mut tcp) {
            if let Some(changed) = slot_cert_changed(&slot, &key) {
                return Err(changed);
            }
            if let Some(failure) = slot_failure(&slot) {
                return Err(CaracolError::Protocol { message: failure });
            }
            return Err(CaracolError::Protocol {
                message: format!("falha no handshake TLS com {host}: {error}"),
            });
        }
        self.persist_decision(&key, &slot)?;
        Ok(StreamOwned::new(conn, tcp))
    }

    /// Depois de um handshake bom, persiste o que o slot
    /// registrou: primeira visita pina, aceite pontual atualiza.
    /// Digital que casou (ou slot vazio) não toca na store.
    fn persist_decision(&self, key: &str, slot: &Arc<Mutex<TofuSlot>>) -> Result<(), CaracolError> {
        let fingerprint = match &*slot.lock().expect("slot TOFU") {
            TofuSlot::First(fingerprint) | TofuSlot::Accepted(fingerprint) => fingerprint.clone(),
            TofuSlot::Changed { .. } => {
                return Err(slot_cert_changed(slot, key)
                    .expect("slot de divergência vira ERR_CERT_CHANGED"));
            }
            TofuSlot::Failed(message) => {
                return Err(CaracolError::Protocol {
                    message: message.clone(),
                });
            }
            TofuSlot::Known | TofuSlot::Pending => return Ok(()),
        };
        let mut store = Store::load(self.store_path.clone())?;
        store.insert(key, &fingerprint);
        store.save()
    }
}

/// O que o verificador TOFU registrou durante o handshake,
/// pro `connect` desfechar depois que ele se completa (ou
/// quebra): pinar é depois do handshake bom, nunca durante.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TofuSlot {
    Pending,
    Known,
    First(String),
    Accepted(String),
    Changed { stored: String, presented: String },
    Failed(String),
}

/// O `ERR_CERT_CHANGED` de um slot de divergência, se for um.
fn slot_cert_changed(slot: &Arc<Mutex<TofuSlot>>, key: &str) -> Option<CaracolError> {
    match &*slot.lock().expect("slot TOFU") {
        TofuSlot::Changed { stored, presented } => Some(CaracolError::CertChanged {
            host: key.to_string(),
            stored: stored.clone(),
            presented: presented.clone(),
        }),
        _ => None,
    }
}

/// A falha registrada no slot (store ilegível), se houver.
fn slot_failure(slot: &Arc<Mutex<TofuSlot>>) -> Option<String> {
    match &*slot.lock().expect("slot TOFU") {
        TofuSlot::Failed(message) => Some(message.clone()),
        _ => None,
    }
}

impl ProtocolPort for GeminiPort {
    fn fetch(&self, request: &Request) -> Result<Response, CaracolError> {
        if request.url.scheme() != "gemini" {
            return Err(CaracolError::Protocol {
                message: format!(
                    "adaptador Gemini chamado para o esquema {}",
                    request.url.scheme()
                ),
            });
        }
        if request.method != Method::Get || request.body.is_some() {
            return Err(CaracolError::UnsupportedMethod {
                scheme: "gemini".to_string(),
                method: request.method.as_str().to_string(),
            });
        }
        let (host, port) = authority(&request.url)?;
        let mut stream = self.connect(&request.url, &host, port)?;
        write_request(&mut stream, &request.url)?;
        let (status, meta) = read_status_line(&mut stream)?;
        respond(request, stream, status, meta)
    }
}

/// Escreve o pedido no fio: a URL crua + CRLF, byte a byte.
fn write_request(stream: &mut TlsStream, url: &Url) -> Result<(), CaracolError> {
    let falha = |error: std::io::Error| CaracolError::Protocol {
        message: format!("falha ao escrever o pedido: {error}"),
    };
    let line = format!("{}\r\n", url.as_str());
    stream.write_all(line.as_bytes()).map_err(falha)?;
    stream.flush().map_err(falha)
}

/// O desfecho de uma linha de status já lida: a tabela da spec
/// §6 que o desenho registra.
fn respond(
    request: &Request,
    stream: TlsStream,
    status: u16,
    meta: String,
) -> Result<Response, CaracolError> {
    match status {
        20 => {
            let mime = if meta.is_empty() {
                "text/gemini".to_string()
            } else {
                meta
            };
            Ok(Response::new(
                20,
                vec![("content-type".to_string(), mime)],
                BodyStream::from_iterator(TlsBody {
                    stream,
                    done: false,
                }),
            ))
        }
        30 | 31 => Ok(Response::new(
            status,
            vec![(
                "location".to_string(),
                resolve_location(request.url.as_str(), &meta),
            )],
            BodyStream::empty(),
        )),
        10 => Err(CaracolError::InputRequired {
            prompt: meta,
            sensitive: false,
        }),
        11 => Err(CaracolError::InputRequired {
            prompt: meta,
            sensitive: true,
        }),
        40..=59 => Err(CaracolError::Protocol {
            message: format!("servidor Gemini respondeu {status}: {meta}"),
        }),
        60..=69 => Err(CaracolError::Protocol {
            message: format!(
                "servidor Gemini exige certificado de cliente (status {status}: {meta}); a V1 não gerencia certificados de cliente"
            ),
        }),
        _ => Err(CaracolError::Protocol {
            message: format!("status Gemini desconhecido: {status}"),
        }),
    }
}

/// A configuração TLS do adaptador, por conexão: a chave da
/// store e o slot são desta conexão.
///
/// A confiança é a **TOFU** (spec §6, ADR-0004): nenhum
/// certificado é conferido contra CA — verificação por CA está
/// fora da spec e o caso comum do Gemini é o autoassinado. O
/// verificador consulta a store XDG pela digital apresentada e
/// registra o desfecho no slot; quem pina é o `connect`, depois
/// do handshake bom.
fn client_config(
    key: String,
    slot: Arc<Mutex<TofuSlot>>,
    store_path: PathBuf,
    accept_cert: bool,
) -> Arc<ClientConfig> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier = Arc::new(TofuVerifier {
        provider: Arc::clone(&provider),
        key,
        store_path,
        accept_cert,
        slot,
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versões de protocolo suportadas pelo rustls")
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Arc::new(config)
}

/// O verificador TOFU: calcula a digital do certificado
/// apresentado, lê a store e decide (a decisão pura é
/// `tofu::decide`). As assinaturas do handshake continuam
/// verificadas de verdade contra a chave do certificado
/// apresentado; a TOFU decide *qual* certificado esperar de
/// cada host.
#[derive(Debug)]
struct TofuVerifier {
    provider: Arc<CryptoProvider>,
    key: String,
    store_path: PathBuf,
    accept_cert: bool,
    slot: Arc<Mutex<TofuSlot>>,
}

impl ServerCertVerifier for TofuVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        let presented = fingerprint_hex(end_entity.as_ref());
        let store = match Store::load(self.store_path.clone()) {
            Ok(store) => store,
            Err(error) => {
                *self.slot.lock().expect("slot TOFU") = TofuSlot::Failed(error.to_string());
                return Err(RustlsError::General("store TOFU ilegível".to_string()));
            }
        };
        match decide(store.get(&self.key), &presented, self.accept_cert) {
            Decision::Pin => {
                *self.slot.lock().expect("slot TOFU") = TofuSlot::First(presented);
                Ok(ServerCertVerified::assertion())
            }
            Decision::Match => {
                *self.slot.lock().expect("slot TOFU") = TofuSlot::Known;
                Ok(ServerCertVerified::assertion())
            }
            Decision::Update => {
                *self.slot.lock().expect("slot TOFU") = TofuSlot::Accepted(presented);
                Ok(ServerCertVerified::assertion())
            }
            Decision::Reject => {
                let stored = store
                    .get(&self.key)
                    .expect("divergência pressupõe entrada na store")
                    .to_string();
                *self.slot.lock().expect("slot TOFU") = TofuSlot::Changed { stored, presented };
                Err(RustlsError::General(
                    "certificado diverge da store TOFU".to_string(),
                ))
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Extrai `(host, porta)` da autoridade da URL; a porta padrão é
/// a do protocolo. Autoridade malformada é `ERR_INVALID_URL`.
/// Função pura e pública: a suíte de testes a exercita direto,
/// sem rede (`tests/gemini_pure.rs`).
pub fn authority(url: &Url) -> Result<(String, u16), CaracolError> {
    let invalid = || CaracolError::InvalidUrl(url.as_str().to_string());
    let rest = url.rest();
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(invalid());
    }
    if let Some(inner) = authority.strip_prefix('[') {
        // Literal IPv6 entre colchetes: `[::1]` ou `[::1]:1965`.
        let Some((host, after)) = inner.split_once(']') else {
            return Err(invalid());
        };
        if host.is_empty() {
            return Err(invalid());
        }
        return match after {
            "" => Ok((host.to_string(), DEFAULT_PORT)),
            _ => match after.strip_prefix(':') {
                Some(port) => Ok((host.to_string(), parse_port(port).ok_or_else(invalid)?)),
                None => Err(invalid()),
            },
        };
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => {
            if host.is_empty() {
                return Err(invalid());
            }
            Ok((host.to_string(), parse_port(port).ok_or_else(invalid)?))
        }
        None => Ok((authority.to_string(), DEFAULT_PORT)),
    }
}

/// Porta textual: só dígitos, dentro do intervalo de `u16`.
/// Pública pela mesma razão de `authority`.
pub fn parse_port(text: &str) -> Option<u16> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Lê a linha de status byte a byte — sem consumir um byte sequer
/// do corpo — até o `\n`, respeitando o teto do protocolo.
fn read_status_line(stream: &mut TlsStream) -> Result<(u16, String), CaracolError> {
    let mut buf: Vec<u8> = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => {
                if buf.is_empty() {
                    return Err(CaracolError::Protocol {
                        message: "o servidor fechou a conexão sem responder".to_string(),
                    });
                }
                break;
            }
            Ok(_) => {
                if byte[0] == b'\n' {
                    break;
                }
                buf.push(byte[0]);
                if buf.len() > MAX_STATUS_LINE {
                    return Err(CaracolError::Protocol {
                        message: format!(
                            "linha de status longa demais (mais de {MAX_STATUS_LINE} bytes)"
                        ),
                    });
                }
            }
            Err(error) => {
                return Err(CaracolError::Protocol {
                    message: format!("falha ao ler a linha de status: {error}"),
                });
            }
        }
    }
    parse_status_line(&buf)
}

/// Interpreta a linha de status: dois dígitos, um espaço e o
/// META (que pode faltar, e aí é vazio). Pública pela mesma razão
/// de `authority`.
pub fn parse_status_line(buf: &[u8]) -> Result<(u16, String), CaracolError> {
    let malformed = || CaracolError::Protocol {
        message: format!(
            "linha de status malformada: {}",
            String::from_utf8_lossy(buf)
        ),
    };
    let line = std::str::from_utf8(buf).map_err(|_| malformed())?;
    let line = line.strip_suffix('\r').unwrap_or(line);
    let mut chars = line.chars();
    let d1 = chars
        .next()
        .filter(|c| c.is_ascii_digit())
        .ok_or_else(malformed)?;
    let d2 = chars
        .next()
        .filter(|c| c.is_ascii_digit())
        .ok_or_else(malformed)?;
    let status: u16 = format!("{d1}{d2}").parse().map_err(|_| malformed())?;
    let meta = match chars.next() {
        None => "",
        Some(' ') => chars.as_str(),
        Some(_) => return Err(malformed()),
    };
    Ok((status, meta.to_string()))
}

/// O corpo em fluxo sobre a conexão TLS viva: lê pedaços sob
/// demanda até o servidor fechar a conexão — no Gemini, fechar é
/// o delimitador do corpo. O `UnexpectedEof` do rustls (fecho sem
/// `close_notify`, o caso comum) é esse fim; outro erro de leitura
/// no meio do corpo vira item `ERR_PROTOCOL` do fluxo.
struct TlsBody {
    stream: TlsStream,
    done: bool,
}

impl Iterator for TlsBody {
    type Item = Result<Vec<u8>, CaracolError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let mut buf = vec![0u8; BODY_CHUNK];
        match self.stream.read(&mut buf) {
            Ok(0) => {
                self.done = true;
                None
            }
            Ok(n) => {
                buf.truncate(n);
                Some(Ok(buf))
            }
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => {
                self.done = true;
                None
            }
            Err(error) => {
                self.done = true;
                Some(Err(CaracolError::Protocol {
                    message: format!("falha ao ler o corpo: {error}"),
                }))
            }
        }
    }
}

/// Resolve o alvo de um redirect (o META dos status 30/31) para
/// URL absoluta contra a URL do pedido, no espírito da RFC 3986
/// §5.2: o núcleo só segue `Location` absoluto, e cápsula real
/// usa alvo relativo. Fragmento nunca vai ao fio. Pública pela
/// mesma razão de `authority`.
pub fn resolve_location(base: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or("");
    if target.is_empty() {
        return base.split('#').next().unwrap_or(base).to_string();
    }
    if target.contains("://") {
        return target.to_string();
    }
    let Some((scheme, rest)) = base.split_once("://") else {
        return target.to_string();
    };
    let (authority, base_path) = split_authority_path(rest);
    if let Some(after) = target.strip_prefix("//") {
        return format!("{scheme}://{after}");
    }
    if target.starts_with('/') {
        return format!("{scheme}://{authority}{target}");
    }
    if let Some(query) = target.strip_prefix('?') {
        return format!("{scheme}://{authority}{base_path}?{query}");
    }
    let (target_path, target_query) = match target.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (target, None),
    };
    let merged = merge_paths(base_path, target_path);
    let cleaned = remove_dot_segments(&merged);
    match target_query {
        Some(query) => format!("{scheme}://{authority}{cleaned}?{query}"),
        None => format!("{scheme}://{authority}{cleaned}"),
    }
}

/// Separa o restante de uma URL (`autoridade/caminho?query`) em
/// autoridade e caminho (sem a query).
fn split_authority_path(rest: &str) -> (&str, &str) {
    let before_query = rest.split_once('?').map_or(rest, |(before, _)| before);
    match before_query.find('/') {
        Some(idx) => (&before_query[..idx], &before_query[idx..]),
        None => (before_query, ""),
    }
}

/// Funde o caminho relativo ao diretório do caminho-base (RFC
/// 3986 §5.2.3): tudo do base até a última `/`, mais o relativo.
fn merge_paths(base_path: &str, relative: &str) -> String {
    if base_path.is_empty() {
        return format!("/{relative}");
    }
    match base_path.rfind('/') {
        Some(idx) => format!("{}{relative}", &base_path[..=idx]),
        None => relative.to_string(),
    }
}

/// Remove os segmentos `.` e `..` de um caminho (RFC 3986
/// §5.2.4), sem nunca subir além da raiz.
fn remove_dot_segments(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut trailing_slash = false;
    for segment in path.split('/') {
        match segment {
            "." => trailing_slash = true,
            ".." => {
                if out.len() > 1 {
                    out.pop();
                }
                trailing_slash = true;
            }
            other => {
                out.push(other);
                trailing_slash = false;
            }
        }
    }
    if trailing_slash {
        out.push("");
    }
    out.join("/")
}
