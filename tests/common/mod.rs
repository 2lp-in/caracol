//! Servidor Gemini de bancada para os testes do adaptador: TLS
//! de verdade (rustls) em `127.0.0.1`, porta efêmera e certificado
//! autoassinado gerado na hora (rcgen). Hermético: nenhuma rede
//! externa, nenhum arquivo do disco, nenhuma chave versionada.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// O que o servidor faz quando um caminho é pedido.
#[derive(Clone)]
enum Route {
    /// Linha de status + corpo (o corpo pode sair em pedaços).
    Respond {
        status_line: String,
        body: Vec<u8>,
        pieces: usize,
    },
    /// Bytes crus no fio, sem montar linha de status.
    Raw(Vec<u8>),
    /// Linha de status e corpo válidos, seguidos de lixo cru no
    /// soquete (um registro TLS inválido no meio do corpo).
    CorruptAfter { status_line: String, body: Vec<u8> },
    /// Aceita o pedido e fecha sem responder nada.
    Hangup,
}

/// Servidor de bancada: rotas por caminho (com a query, quando
/// houver) e o registro de todas as linhas de pedido recebidas.
pub struct BenchServer {
    port: u16,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    requests: Arc<Mutex<Vec<String>>>,
    config: Arc<RwLock<Arc<ServerConfig>>>,
    cert_der: Arc<Mutex<Vec<u8>>>,
}

impl BenchServer {
    pub fn start() -> BenchServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind da bancada");
        let port = listener.local_addr().expect("endereço da bancada").port();
        let routes: Arc<Mutex<HashMap<String, Route>>> = Arc::new(Mutex::new(HashMap::new()));
        let requests: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let (config, der) = build_server_config();
        let config = Arc::new(RwLock::new(config));
        let cert_der = Arc::new(Mutex::new(der));
        let server = BenchServer {
            port,
            routes: Arc::clone(&routes),
            requests: Arc::clone(&requests),
            config: Arc::clone(&config),
            cert_der: Arc::clone(&cert_der),
        };
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let routes = Arc::clone(&routes);
                let requests = Arc::clone(&requests);
                // A configuração corrente: rotação de certificado
                // troca o que as PRÓXIMAS conexões recebem, no
                // mesmo host:porta.
                let config = config.read().expect("configuração da bancada").clone();
                thread::spawn(move || handle(stream, config, routes, requests));
            }
        });
        server
    }

    /// A porta efêmera do servidor.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Os bytes DER do certificado corrente do servidor.
    pub fn certificate_der(&self) -> Vec<u8> {
        self.cert_der
            .lock()
            .expect("certificado da bancada")
            .clone()
    }

    /// Troca o certificado do servidor (mesmo host:porta) por um
    /// novo, gerado na hora, e devolve os bytes DER dele. As
    /// conexões seguintes apresentam o certificado novo.
    pub fn rotate_certificate(&self) -> Vec<u8> {
        let (config, der) = build_server_config();
        *self.config.write().expect("configuração da bancada") = config;
        *self.cert_der.lock().expect("certificado da bancada") = der.clone();
        der
    }

    /// Responde `status_line` e o corpo de uma vez.
    pub fn route(&self, path: &str, status_line: &str, body: &[u8]) {
        self.insert(
            path,
            Route::Respond {
                status_line: status_line.to_string(),
                body: body.to_vec(),
                pieces: 1,
            },
        );
    }

    /// Responde `status_line` e o corpo fatiado em `pieces`
    /// escritas separadas, para o cliente provar o fluxo.
    pub fn route_in_pieces(&self, path: &str, status_line: &str, body: &[u8], pieces: usize) {
        self.insert(
            path,
            Route::Respond {
                status_line: status_line.to_string(),
                body: body.to_vec(),
                pieces: pieces.max(1),
            },
        );
    }

    /// Escreve os bytes crus no fio (linha de status malformada).
    pub fn route_raw(&self, path: &str, bytes: &[u8]) {
        self.insert(path, Route::Raw(bytes.to_vec()));
    }

    /// Responde certo e depois cospe lixo cru no soquete: o
    /// cliente lê o começo do corpo e bate num erro de TLS.
    pub fn route_corrupt_after(&self, path: &str, status_line: &str, body: &[u8]) {
        self.insert(
            path,
            Route::CorruptAfter {
                status_line: status_line.to_string(),
                body: body.to_vec(),
            },
        );
    }

    /// Aceita o pedido e fecha a conexão sem responder.
    pub fn route_hangup(&self, path: &str) {
        self.insert(path, Route::Hangup);
    }

    fn insert(&self, path: &str, route: Route) {
        self.routes
            .lock()
            .expect("rotas da bancada")
            .insert(path.to_string(), route);
    }

    /// A URL completa de um caminho neste servidor.
    pub fn url(&self, path: &str) -> String {
        format!("gemini://127.0.0.1:{}{path}", self.port)
    }

    /// As linhas de pedido recebidas, em ordem (a URL crua, sem o
    /// CRLF).
    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("pedidos da bancada").clone()
    }
}

/// A bancada sobe, tem porta e certificado, e a rotação troca
/// o certificado apresentado mantendo o host:porta. (Teste da
/// própria bancada: mora aqui porque é incluída como módulo
/// pelos binários de teste que a usam.)
#[test]
fn bench_server_config() {
    let server = BenchServer::start();
    assert!(server.port() > 0);
    let original = server.certificate_der();
    assert!(!original.is_empty());
    let rotated = server.rotate_certificate();
    assert_ne!(rotated, original);
    assert_eq!(server.certificate_der(), rotated);
}

fn build_server_config() -> (Arc<ServerConfig>, Vec<u8>) {
    let certified =
        rcgen::generate_simple_self_signed(vec!["localhost".to_string(), "127.0.0.1".to_string()])
            .expect("certificado autoassinado da bancada");
    let cert: CertificateDer<'static> = certified.cert.der().clone();
    let der = cert.as_ref().to_vec();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
        certified.signing_key.serialize_der(),
    ));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versões de protocolo do rustls")
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .expect("configuração TLS da bancada");
    (Arc::new(config), der)
}

fn handle(
    stream: TcpStream,
    config: Arc<ServerConfig>,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    requests: Arc<Mutex<Vec<String>>>,
) {
    // Leitura com timeout folgado: quem nunca escreve o pedido
    // (cliente quebrado) não segura a bancada — nem a suíte —,
    // mas o handshake sob carga (esteira, mutação) tem tempo de
    // se completar; com 1 s a bancada derrubava handshakes
    // legítimos e a prova ficava corrida.
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let raw = stream.try_clone().ok();
    let Ok(conn) = ServerConnection::new(config) else {
        return;
    };
    let tls = StreamOwned::new(conn, stream);
    let mut reader = BufReader::new(tls);
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let request_line = line.trim_end_matches(['\r', '\n']).to_string();
    requests
        .lock()
        .expect("pedidos da bancada")
        .push(request_line.clone());
    let path = request_path(&request_line);
    let route = routes.lock().expect("rotas da bancada").get(&path).cloned();
    let stream = reader.get_mut();
    match route {
        Some(Route::Respond {
            status_line,
            body,
            pieces,
        }) => {
            let _ = stream.write_all(format!("{status_line}\r\n").as_bytes());
            write_in_pieces(stream, &body, pieces);
            let _ = stream.flush();
        }
        Some(Route::Raw(bytes)) => {
            let _ = stream.write_all(&bytes);
            let _ = stream.flush();
        }
        Some(Route::CorruptAfter { status_line, body }) => {
            let _ = stream.write_all(format!("{status_line}\r\n").as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
            // O lixo espera o cliente consumir a parte boa: sem a
            // pausa, o registro inválido pode ser processado ainda
            // na leitura da linha de status e a prova fica corrida.
            thread::sleep(Duration::from_millis(300));
            if let Some(mut raw) = raw {
                let _ = raw.write_all(&[0xFF; 69]);
                let _ = raw.flush();
            }
        }
        Some(Route::Hangup) => {}
        None => {
            let _ = stream.write_all(b"51 caminho nao programado na bancada\r\n");
            let _ = stream.flush();
        }
    }
}

/// O caminho (com a query) de uma linha de pedido Gemini: tudo a
/// partir da primeira `/` depois da autoridade.
fn request_path(request_line: &str) -> String {
    let after_scheme = request_line
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(request_line);
    match after_scheme.find('/') {
        Some(idx) => after_scheme[idx..].to_string(),
        None => "/".to_string(),
    }
}

fn write_in_pieces(
    stream: &mut StreamOwned<ServerConnection, TcpStream>,
    body: &[u8],
    pieces: usize,
) {
    if body.is_empty() {
        return;
    }
    let size = body.len().div_ceil(pieces);
    for chunk in body.chunks(size) {
        if stream.write_all(chunk).is_err() {
            return;
        }
        let _ = stream.flush();
        thread::sleep(Duration::from_millis(5));
    }
}
