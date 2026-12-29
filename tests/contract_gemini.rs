//! Suíte de contrato da porta, rodada contra o adaptador Gemini
//! de verdade e o servidor de bancada (TLS local, hermético) —
//! a mesma suíte que o fake passa em `tests/contract_fake.rs`.

#[allow(dead_code)]
mod common;

use caracol::contract;
use caracol::core::Request;
use caracol::gemini::GeminiPort;
use caracol::redirect::RedirectPolicy;
use common::BenchServer;

/// Porta Gemini com a store TOFU isolada num diretório
/// temporário único por chamada: a store real de quem roda a
/// suíte nunca é tocada, e porta efêmera reusada entre
/// servidores de bancada não herda pin de outro teste (ticket
/// #7: com a TOFU, `GeminiPort::new()` pinaria na store XDG
/// compartilhada e a suíte ficaria corrida).
fn porta_isolada() -> GeminiPort {
    static CONTADOR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let unico = CONTADOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("caracol-bancada-{}-{unico}", std::process::id()));
    GeminiPort::with_tofu_store(dir.join("known_hosts"), false)
}

#[test]
fn contrato_corpo_integro_e_na_ordem() {
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"# Ola\nmundo gemini");
    let port = porta_isolada();
    contract::assert_body_intact(&port, &server.url("/pagina"), b"# Ola\nmundo gemini");
}

#[test]
fn contrato_corpo_em_pedacos_chega_integro() {
    let server = BenchServer::start();
    server.route_in_pieces("/lento", "20 text/plain", b"0123456789abcdef", 8);
    let port = porta_isolada();
    contract::assert_body_intact(&port, &server.url("/lento"), b"0123456789abcdef");
}

#[test]
fn contrato_status_e_headers_como_vieram() {
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini; charset=utf-8", b"# Ola");
    let port = porta_isolada();
    contract::assert_status_and_header(
        &port,
        &server.url("/pagina"),
        20,
        "Content-Type",
        "text/gemini; charset=utf-8",
    );
}

#[test]
fn contrato_porta_nao_segue_redirect_sozinha() {
    let server = BenchServer::start();
    let destino = server.url("/nova");
    server.route("/velha", &format!("30 {destino}"), b"");
    let port = porta_isolada();
    contract::assert_port_does_not_follow_redirects(&port, &server.url("/velha"), &destino);
}

#[test]
fn contrato_erro_do_adaptador_propaga_com_codigo() {
    let server = BenchServer::start();
    server.route("/sumiu", "51 nao encontrado", b"");
    let port = porta_isolada();
    contract::assert_error_code(&port, &server.url("/sumiu"), "ERR_PROTOCOL");
}

#[test]
fn contrato_status_10_pede_input() {
    let server = BenchServer::start();
    server.route("/pergunta", "10 Como voce se chama?", b"");
    let port = porta_isolada();
    contract::assert_input_required(&port, &server.url("/pergunta"), false);
}

#[test]
fn contrato_status_11_pede_input_sensivel() {
    let server = BenchServer::start();
    server.route("/segredo", "11 Senha:", b"");
    let port = porta_isolada();
    contract::assert_input_required(&port, &server.url("/segredo"), true);
}

#[test]
#[should_panic]
fn contrato_detecta_sensibilidade_divergente() {
    // A rota é 10 (não sensível) e a asserção espera sensível:
    // a asserção de contrato tem que pegar a divergência.
    let server = BenchServer::start();
    server.route("/pergunta", "10 Como voce se chama?", b"");
    let port = porta_isolada();
    contract::assert_input_required(&port, &server.url("/pergunta"), true);
}

#[test]
fn politica_do_nucleo_segue_cadeia_dentro_do_teto() {
    let server = BenchServer::start();
    server.route("/a", &format!("30 {}", server.url("/b")), b"");
    server.route("/b", &format!("31 {}", server.url("/fim")), b"");
    server.route("/fim", "20 text/gemini", b"chegou");
    let port = porta_isolada();
    let request = Request::new(&server.url("/a")).unwrap();
    let mut response = RedirectPolicy::default().follow(&port, &request).unwrap();
    assert_eq!(response.status, 20);
    assert_eq!(response.body.collect().unwrap(), b"chegou");
}

#[test]
fn politica_do_nucleo_estoura_teto_em_laco() {
    let server = BenchServer::start();
    let alvo = server.url("/laco");
    server.route("/laco", &format!("30 {alvo}"), b"");
    let port = porta_isolada();
    let request = Request::new(&alvo).unwrap();
    let policy = RedirectPolicy { max_redirects: 2 };
    let erro = policy.follow(&port, &request).unwrap_err();
    assert_eq!(erro.code(), "ERR_TOO_MANY_REDIRECTS");
}
