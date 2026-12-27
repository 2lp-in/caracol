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
use std::sync::Arc;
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
    config: Arc<ClientConfig>,
}

impl Default for GeminiPort {
    fn default() -> Self {
        GeminiPort::new()
    }
}

impl GeminiPort {
    pub fn new() -> GeminiPort {
        GeminiPort {
            config: client_config(),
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
        let tcp = tcp.ok_or_else(|| CaracolError::Protocol {
            message: format!("falha ao conectar em {host}:{port}: {failure}"),
        })?;
        let _ = tcp.set_read_timeout(Some(TIMEOUT));
        let _ = tcp.set_write_timeout(Some(TIMEOUT));
        let conn = ClientConnection::new(Arc::clone(&self.config), server_name).map_err(
            |error| CaracolError::Protocol {
                message: format!("falha ao abrir a sessão TLS: {error}"),
            },
        )?;
        Ok(StreamOwned::new(conn, tcp))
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
                    BodyStream::from_iter(TlsBody {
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

/// A configuração TLS do adaptador.
///
/// **Pré-TOFU (fronteira do ticket #7):** nenhum certificado é
/// conferido contra CA — verificação por CA está fora da spec §6
/// e o caso comum do Gemini é o autoassinado. O verificador abaixo
/// aceita o certificado apresentado; o #7 troca este ponto, e só
/// este ponto, pela pinagem de impressão digital com store XDG e
/// `ERR_CERT_CHANGED`.
fn client_config() -> Arc<ClientConfig> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier = Arc::new(AcceptAnyCert {
        provider: Arc::clone(&provider),
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versões de protocolo suportadas pelo rustls")
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Arc::new(config)
}

/// Verificador que aceita qualquer certificado (pré-TOFU — ver
/// `client_config`). As assinaturas do handshake continuam
/// verificadas de verdade contra a chave do certificado
/// apresentado; o que ainda não existe é a decisão de confiança
/// sobre *qual* certificado esperar de cada host (isso é o #7).
#[derive(Debug)]
struct AcceptAnyCert {
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for AcceptAnyCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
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
