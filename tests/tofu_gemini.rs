//! A TOFU contra a bancada TLS (ticket #7): primeira visita
//! pina, segunda passa, certificado trocado no mesmo host:porta
//! falha com `ERR_CERT_CHANGED`, aceite pontual atualiza e
//! entrada removida volta a ser primeira visita. Cada prova usa
//! a sua store temporária — a store real de quem roda a suíte
//! nunca é tocada.

#[allow(dead_code)]
mod common;

use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::thread;

use caracol::core::Request;
use caracol::error::CaracolError;
use caracol::gemini::GeminiPort;
use caracol::port::ProtocolPort;
use caracol::tofu::fingerprint_hex;
use common::BenchServer;

fn diretorio_temporario(nome: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("caracol-tofu-gemini-{}-{nome}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn chave(server: &BenchServer) -> String {
    format!("127.0.0.1:{}", server.port())
}

fn fetch(port: &GeminiPort, url: &str) -> Result<caracol::core::Response, CaracolError> {
    port.fetch(&Request::new(url).unwrap())
}

#[test]
fn primeira_visita_pina_e_entrega_o_corpo() {
    let dir = diretorio_temporario("pina");
    let store = dir.join("known_hosts");
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo pinado");
    let port = GeminiPort::with_tofu_store(store.clone(), false);
    let mut response = fetch(&port, &server.url("/pagina")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"corpo pinado");
    let digital = fingerprint_hex(&server.certificate_der());
    let texto = std::fs::read_to_string(&store).unwrap();
    assert_eq!(texto, format!("{} {digital}\n", chave(&server)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn segunda_visita_com_o_mesmo_certificado_passa_sem_tocar_na_store() {
    let dir = diretorio_temporario("segunda");
    let store = dir.join("known_hosts");
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"de novo");
    let port = GeminiPort::with_tofu_store(store.clone(), false);
    let _ = fetch(&port, &server.url("/pagina")).unwrap();
    let antes = std::fs::read_to_string(&store).unwrap();
    let mut response = fetch(&port, &server.url("/pagina")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"de novo");
    assert_eq!(std::fs::read_to_string(&store).unwrap(), antes);
    assert_eq!(server.requests().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn certificado_trocado_falha_com_as_duas_digitais_e_store_intacta() {
    let dir = diretorio_temporario("trocado");
    let store = dir.join("known_hosts");
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo");
    let port = GeminiPort::with_tofu_store(store.clone(), false);
    let _ = fetch(&port, &server.url("/pagina")).unwrap();
    let guardada = fingerprint_hex(&server.certificate_der());
    let novo_der = server.rotate_certificate();
    let apresentada = fingerprint_hex(&novo_der);
    assert_ne!(guardada, apresentada);
    let erro = fetch(&port, &server.url("/pagina")).unwrap_err();
    assert_eq!(erro.code(), "ERR_CERT_CHANGED");
    match &erro {
        CaracolError::CertChanged {
            host,
            stored,
            presented,
        } => {
            assert_eq!(host, &chave(&server));
            assert_eq!(stored, &guardada);
            assert_eq!(presented, &apresentada);
        }
        outro => panic!("esperava CertChanged, veio {outro:?}"),
    }
    let texto = erro.to_string();
    assert!(texto.contains(&guardada), "sem a guardada: {texto}");
    assert!(texto.contains(&apresentada), "sem a apresentada: {texto}");
    // A store segue com a digital antiga e nenhum pedido novo
    // chegou ao servidor: o handshake foi recusado.
    let gravado = std::fs::read_to_string(&store).unwrap();
    assert_eq!(gravado, format!("{} {guardada}\n", chave(&server)));
    assert_eq!(server.requests().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aceite_pontual_passa_e_atualiza_a_entrada() {
    let dir = diretorio_temporario("aceite");
    let store = dir.join("known_hosts");
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo novo");
    let port = GeminiPort::with_tofu_store(store.clone(), false);
    let _ = fetch(&port, &server.url("/pagina")).unwrap();
    let novo_der = server.rotate_certificate();
    let apresentada = fingerprint_hex(&novo_der);
    // Sem aceite, segue recusado.
    let erro = fetch(&port, &server.url("/pagina")).unwrap_err();
    assert_eq!(erro.code(), "ERR_CERT_CHANGED");
    // Com aceite pontual, passa — e a entrada é atualizada.
    let port_aceite = GeminiPort::with_tofu_store(store.clone(), true);
    let mut response = fetch(&port_aceite, &server.url("/pagina")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"corpo novo");
    let gravado = std::fs::read_to_string(&store).unwrap();
    assert_eq!(gravado, format!("{} {apresentada}\n", chave(&server)));
    // E a visita seguinte, já sem a flag, casa com a digital nova.
    let mut response = fetch(&port, &server.url("/pagina")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"corpo novo");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn entrada_removida_volta_a_ser_primeira_visita() {
    let dir = diretorio_temporario("removida");
    let store = dir.join("known_hosts");
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo");
    let port = GeminiPort::with_tofu_store(store.clone(), false);
    let _ = fetch(&port, &server.url("/pagina")).unwrap();
    let novo_der = server.rotate_certificate();
    let apresentada = fingerprint_hex(&novo_der);
    let erro = fetch(&port, &server.url("/pagina")).unwrap_err();
    assert_eq!(erro.code(), "ERR_CERT_CHANGED");
    // O segundo aceite explícito: remover a entrada à mão.
    std::fs::remove_file(&store).unwrap();
    let mut response = fetch(&port, &server.url("/pagina")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"corpo");
    let gravado = std::fs::read_to_string(&store).unwrap();
    assert_eq!(gravado, format!("{} {apresentada}\n", chave(&server)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn store_malformada_e_erro_de_protocolo_com_a_causa() {
    let dir = diretorio_temporario("malformada");
    let store = dir.join("known_hosts");
    std::fs::write(&store, "isto nao e uma store valida\n").unwrap();
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo");
    let port = GeminiPort::with_tofu_store(store, false);
    let erro = fetch(&port, &server.url("/pagina")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    assert!(
        erro.to_string().contains("malformada"),
        "sem a causa da store: {erro}"
    );
    // Nenhum pedido chegou: sem store confiável não há fetch.
    assert!(server.requests().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_quebrado_nao_pina_nada() {
    let dir = diretorio_temporario("quebrado");
    let store = dir.join("known_hosts");
    // Um ouvinte TCP cru que aceita e derruba a conexão no meio
    // do ClientHello: o handshake nunca se completa.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let porta = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.write_all(b"isto nao e TLS\r\n");
            let _ = stream.flush();
            drop(stream);
        }
    });
    let port = GeminiPort::with_tofu_store(store.clone(), false);
    let erro = fetch(&port, &format!("gemini://127.0.0.1:{porta}/pagina")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    assert!(!store.exists(), "handshake quebrado não pode criar a store");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn binario_pina_recusa_com_13_e_aceita_com_a_flag() {
    let dir = diretorio_temporario("binario");
    let xdg = dir.join("xdg");
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"via binario");
    let url = server.url("/pagina");
    let binario = env!("CARGO_BIN_EXE_caracol");
    let roda = |extra: &[&str]| {
        Command::new(binario)
            .arg(&url)
            .args(extra)
            .env("XDG_DATA_HOME", &xdg)
            .output()
            .expect("o binário caracol deve rodar")
    };
    // Primeira visita pelo binário: pina na store do XDG dado.
    let saida = roda(&[]);
    assert_eq!(saida.status.code(), Some(0));
    assert_eq!(saida.stdout, b"via binario");
    let store = xdg.join("caracol/known_hosts");
    let guardada = fingerprint_hex(&server.certificate_der());
    assert_eq!(
        std::fs::read_to_string(&store).unwrap(),
        format!("{} {guardada}\n", chave(&server))
    );
    // Certificado trocado: saída 13 e o erro nomeado com as duas
    // digitais em stderr.
    let novo_der = server.rotate_certificate();
    let apresentada = fingerprint_hex(&novo_der);
    let saida = roda(&[]);
    assert_eq!(saida.status.code(), Some(13));
    let stderr = String::from_utf8(saida.stderr).unwrap();
    assert!(stderr.contains("ERR_CERT_CHANGED"), "stderr: {stderr}");
    assert!(stderr.contains(&guardada), "stderr: {stderr}");
    assert!(stderr.contains(&apresentada), "stderr: {stderr}");
    // Com --accept-cert: passa e atualiza.
    let saida = roda(&["--accept-cert"]);
    assert_eq!(saida.status.code(), Some(0));
    assert_eq!(saida.stdout, b"via binario");
    assert_eq!(
        std::fs::read_to_string(&store).unwrap(),
        format!("{} {apresentada}\n", chave(&server))
    );
    let _ = std::fs::remove_dir_all(&dir);
}
