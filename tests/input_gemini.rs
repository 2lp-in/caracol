//! Status 10/11 respondidos de ponta a ponta contra a bancada
//! TLS do #5 (ticket #6): a política de input sobre o adaptador
//! Gemini de verdade, a CLI com a flag ligada e o binário — com
//! a prova de que o valor de um 11 não aparece em nenhuma saída.

#[allow(dead_code)]
mod common;

use std::process::Command;

use caracol::cli::{Options, Parsed, execute, parse_args};
use caracol::core::Request;
use caracol::gemini::GeminiPort;
use caracol::input::InputPolicy;
use caracol::redirect::RedirectPolicy;
use caracol::registry::Registry;
use common::BenchServer;

const SEGREDO: &str = "senha super secreta!";
const SEGREDO_CODIFICADO: &str = "senha%20super%20secreta%21";

fn registry_gemini() -> Registry {
    let mut registry = Registry::new();
    registry.register("gemini", Box::new(porta_isolada()));
    registry
}

fn options(args: &[&str]) -> Options {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    match parse_args(&owned).unwrap() {
        Parsed::Run(options) => options,
        outro => panic!("esperava Run, veio {outro:?}"),
    }
}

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
fn status_10_respondido_ponta_a_ponta() {
    let server = BenchServer::start();
    server.route("/pergunta", "10 Como voce se chama?", b"");
    server.route("/pergunta?maria%20silva", "20 text/gemini", b"ola, maria");
    let port = porta_isolada();
    let policy = InputPolicy {
        input: Some("maria silva".to_string()),
        redirects: RedirectPolicy::default(),
    };
    let request = Request::new(&server.url("/pergunta")).unwrap();
    let mut response = policy.follow(&port, &request).unwrap();
    assert_eq!(response.status, 20);
    assert_eq!(response.body.collect().unwrap(), b"ola, maria");
    assert_eq!(
        server.requests(),
        [
            server.url("/pergunta"),
            server.url("/pergunta?maria%20silva")
        ]
    );
}

#[test]
fn status_11_respondido_e_segredo_fora_das_saidas_da_cli() {
    let server = BenchServer::start();
    server.route("/segredo", "11 Senha:", b"");
    server.route(
        &format!("/segredo?{SEGREDO_CODIFICADO}"),
        "20 text/gemini",
        b"dentro",
    );
    let url = server.url("/segredo");
    let options = options(&["--input", SEGREDO, "-v", &url]);
    let registry = registry_gemini();
    let mut body: Vec<u8> = Vec::new();
    let mut diag: Vec<u8> = Vec::new();
    let code = execute(&options, &registry, &mut body, &mut diag);
    assert_eq!(code, 0);
    assert_eq!(body, b"dentro");
    let diag = String::from_utf8(diag).unwrap();
    assert!(
        !diag.contains(SEGREDO),
        "segredo cru vazou pro diagnóstico: {diag}"
    );
    assert!(
        !diag.contains(SEGREDO_CODIFICADO),
        "segredo codificado vazou pro diagnóstico: {diag}"
    );
    assert!(
        !String::from_utf8(body).unwrap().contains(SEGREDO),
        "segredo vazou pro corpo"
    );
}

#[test]
fn status_11_repetido_termina_em_erro_sem_segredo() {
    let server = BenchServer::start();
    server.route("/segredo", "11 Senha:", b"");
    server.route(&format!("/segredo?{SEGREDO_CODIFICADO}"), "11 Senha:", b"");
    let url = server.url("/segredo");
    let options = options(&["--input", SEGREDO, "-v", &url]);
    let registry = registry_gemini();
    let mut body: Vec<u8> = Vec::new();
    let mut diag: Vec<u8> = Vec::new();
    let code = execute(&options, &registry, &mut body, &mut diag);
    assert_eq!(code, 11);
    let diag = String::from_utf8(diag).unwrap();
    assert!(diag.contains("ERR_INPUT_REQUIRED"), "diag: {diag}");
    assert!(!diag.contains(SEGREDO), "segredo cru no erro: {diag}");
    assert!(
        !diag.contains(SEGREDO_CODIFICADO),
        "segredo codificado no erro: {diag}"
    );
}

#[test]
fn status_10_sem_input_na_cli_e_erro_nomeado_com_o_pedido() {
    let server = BenchServer::start();
    server.route("/pergunta", "10 Como voce se chama?", b"");
    let url = server.url("/pergunta");
    let options = options(&[&url]);
    let registry = registry_gemini();
    let mut body: Vec<u8> = Vec::new();
    let mut diag: Vec<u8> = Vec::new();
    let code = execute(&options, &registry, &mut body, &mut diag);
    assert_eq!(code, 11);
    let diag = String::from_utf8(diag).unwrap();
    assert!(diag.contains("ERR_INPUT_REQUIRED"), "diag: {diag}");
    assert!(diag.contains("Como voce se chama?"), "diag: {diag}");
    // Um pedido só foi ao fio: sem a flag, nada de segunda ida.
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn binario_responde_11_sem_vazar_o_segredo() {
    let server = BenchServer::start();
    server.route("/segredo", "11 Senha:", b"");
    server.route(
        &format!("/segredo?{SEGREDO_CODIFICADO}"),
        "20 text/gemini",
        b"dentro",
    );
    let xdg =
        std::env::temp_dir().join(format!("caracol-bancada-xdg-input-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_caracol"))
        .env("XDG_DATA_HOME", &xdg)
        .args([
            server.url("/segredo"),
            "--input".to_string(),
            SEGREDO.to_string(),
            "-v".to_string(),
        ])
        .output()
        .expect("o binário caracol deve rodar");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"dentro");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains(SEGREDO), "segredo cru no stderr: {stderr}");
    assert!(
        !stderr.contains(SEGREDO_CODIFICADO),
        "segredo codificado no stderr: {stderr}"
    );
}
