//! O adaptador Gemini contra o servidor de bancada: uma prova
//! por classe de status da spec §6, a resolução de redirect
//! relativo, as recusas do adaptador e o binário ponta a ponta.

#[allow(dead_code)]
mod common;

use std::net::TcpListener;
use std::process::Command;

use caracol::core::{Method, Request, Response};
use caracol::error::CaracolError;
use caracol::gemini::GeminiPort;
use caracol::port::ProtocolPort;
use caracol::redirect::RedirectPolicy;
use common::BenchServer;

fn fetch(port: &GeminiPort, url: &str) -> Result<Response, CaracolError> {
    port.fetch(&Request::new(url).unwrap())
}

fn fetch_seguindo(port: &GeminiPort, url: &str) -> Result<Response, CaracolError> {
    let request = Request::new(url).unwrap();
    RedirectPolicy::default().follow(port, &request)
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

/// XDG_DATA_HOME isolado e único por chamada, pros testes do
/// binário: a store TOFU do processo filho fica num diretório
/// temporário, nunca na store real de quem roda a suíte.
fn xdg_isolado() -> std::path::PathBuf {
    static CONTADOR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let unico = CONTADOR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "caracol-bancada-xdg-{}-{unico}",
        std::process::id()
    ))
}

#[test]
fn sucesso_20_entrega_mime_e_corpo_cru() {
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"# Ola\n=> /outra link cru");
    let port = porta_isolada();
    let mut response = fetch(&port, &server.url("/pagina")).unwrap();
    assert_eq!(response.status, 20);
    assert_eq!(response.header("content-type"), Some("text/gemini"));
    assert_eq!(
        response.body.collect().unwrap(),
        b"# Ola\n=> /outra link cru"
    );
}

#[test]
fn sucesso_20_sem_meta_usa_text_gemini() {
    let server = BenchServer::start();
    server.route("/sem-meta", "20", b"corpo");
    let port = porta_isolada();
    let response = fetch(&port, &server.url("/sem-meta")).unwrap();
    assert_eq!(response.header("content-type"), Some("text/gemini"));
}

#[test]
fn redirect_30_devolve_o_alvo_sem_seguir() {
    let server = BenchServer::start();
    let destino = server.url("/nova");
    server.route("/velha", &format!("30 {destino}"), b"");
    server.route("/nova", "20 text/gemini", b"nova");
    let port = porta_isolada();
    let response = fetch(&port, &server.url("/velha")).unwrap();
    assert_eq!(response.status, 30);
    assert_eq!(response.header("location"), Some(destino.as_str()));
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn redirect_31_tambem_devolve_o_alvo() {
    let server = BenchServer::start();
    let destino = server.url("/nova");
    server.route("/velha", &format!("31 {destino}"), b"");
    let port = porta_isolada();
    let response = fetch(&port, &server.url("/velha")).unwrap();
    assert_eq!(response.status, 31);
    assert_eq!(response.header("location"), Some(destino.as_str()));
}

#[test]
fn redirect_relativo_de_caminho_absoluto_e_resolvido() {
    let server = BenchServer::start();
    server.route("/dir/pag", "30 /nova", b"");
    server.route("/nova", "20 text/gemini", b"resolvida");
    let port = porta_isolada();
    let mut response = fetch_seguindo(&port, &server.url("/dir/pag")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"resolvida");
    assert_eq!(server.requests()[1], server.url("/nova"));
}

#[test]
fn redirect_relativo_no_mesmo_diretorio_e_resolvido() {
    let server = BenchServer::start();
    server.route("/dir/pag", "30 outra", b"");
    server.route("/dir/outra", "20 text/gemini", b"ao lado");
    let port = porta_isolada();
    let mut response = fetch_seguindo(&port, &server.url("/dir/pag")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"ao lado");
    assert_eq!(server.requests()[1], server.url("/dir/outra"));
}

#[test]
fn redirect_relativo_que_sobe_um_nivel_e_resolvido() {
    let server = BenchServer::start();
    server.route("/a/b/pag", "30 ../topo", b"");
    server.route("/a/topo", "20 text/gemini", b"no topo");
    let port = porta_isolada();
    let mut response = fetch_seguindo(&port, &server.url("/a/b/pag")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"no topo");
    assert_eq!(server.requests()[1], server.url("/a/topo"));
}

#[test]
fn redirect_so_com_query_troca_a_query() {
    let server = BenchServer::start();
    server.route("/busca", "30 ?q=caracol", b"");
    server.route("/busca?q=caracol", "20 text/gemini", b"resultado");
    let port = porta_isolada();
    let mut response = fetch_seguindo(&port, &server.url("/busca")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"resultado");
    assert_eq!(server.requests()[1], server.url("/busca?q=caracol"));
}

#[test]
fn redirect_com_fragmento_descarta_o_fragmento() {
    let server = BenchServer::start();
    server.route("/x", "30 /y#secao", b"");
    server.route("/y", "20 text/gemini", b"sem fragmento");
    let port = porta_isolada();
    let mut response = fetch_seguindo(&port, &server.url("/x")).unwrap();
    assert_eq!(response.body.collect().unwrap(), b"sem fragmento");
    assert_eq!(server.requests()[1], server.url("/y"));
}

#[test]
fn status_10_e_input_required_com_o_pedido_do_servidor() {
    let server = BenchServer::start();
    server.route("/pergunta", "10 Como voce se chama?", b"");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/pergunta")).unwrap_err();
    assert_eq!(erro.code(), "ERR_INPUT_REQUIRED");
    match &erro {
        CaracolError::InputRequired { prompt, sensitive } => {
            assert_eq!(prompt, "Como voce se chama?");
            assert!(!sensitive);
        }
        outro => panic!("esperava InputRequired, veio {outro:?}"),
    }
}

#[test]
fn status_11_e_input_required_sensivel() {
    let server = BenchServer::start();
    server.route("/segredo", "11 Senha:", b"");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/segredo")).unwrap_err();
    assert_eq!(erro.code(), "ERR_INPUT_REQUIRED");
    match &erro {
        CaracolError::InputRequired { prompt, sensitive } => {
            assert_eq!(prompt, "Senha:");
            assert!(sensitive);
        }
        outro => panic!("esperava InputRequired sensível, veio {outro:?}"),
    }
}

#[test]
fn status_40_e_erro_com_status_e_meta_do_servidor() {
    let server = BenchServer::start();
    server.route("/manutencao", "40 manutencao ate as 18h", b"");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/manutencao")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    let texto = erro.to_string();
    assert!(texto.contains("40"), "sem o status: {texto}");
    assert!(
        texto.contains("manutencao ate as 18h"),
        "sem o META: {texto}"
    );
}

#[test]
fn status_51_e_erro_com_status_e_meta_do_servidor() {
    let server = BenchServer::start();
    server.route("/sumiu", "51 pagina nao encontrada", b"");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/sumiu")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    let texto = erro.to_string();
    assert!(texto.contains("51"), "sem o status: {texto}");
    assert!(
        texto.contains("pagina nao encontrada"),
        "sem o META: {texto}"
    );
}

#[test]
fn status_60_e_recusa_explicita_de_certificado() {
    let server = BenchServer::start();
    server.route("/restrito", "60 certificado de cliente necessario", b"");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/restrito")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    let texto = erro.to_string();
    assert!(texto.contains("certificado"), "sem a recusa: {texto}");
}

#[test]
fn status_desconhecido_e_erro_de_protocolo() {
    let server = BenchServer::start();
    server.route("/estranho", "99 bogus", b"");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/estranho")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    assert!(erro.to_string().contains("99"));
}

#[test]
fn linha_de_status_malformada_e_erro_de_protocolo() {
    let server = BenchServer::start();
    server.route_raw("/cru", b"XX isto nao e uma linha de status\r\n");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/cru")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn linha_de_status_no_teto_exato_do_protocolo_passa() {
    // 2 dígitos + espaço + 1025 de META + CR = 1029 bytes no
    // buffer de leitura: exatamente o teto, nem um byte a mais.
    let meta = "m".repeat(1025);
    let server = BenchServer::start();
    server.route("/teto", &format!("20 {meta}"), b"corpo");
    let port = porta_isolada();
    let response = fetch(&port, &server.url("/teto")).unwrap();
    assert_eq!(response.header("content-type"), Some(meta.as_str()));
}

#[test]
fn linha_de_status_alem_do_teto_e_erro_de_protocolo() {
    let meta = "m".repeat(2000);
    let server = BenchServer::start();
    server.route("/longa", &format!("20 {meta}"), b"corpo");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/longa")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
    assert!(
        erro.to_string().contains("longa demais"),
        "sem o motivo: {erro}"
    );
}

#[test]
fn corpo_corrompido_no_meio_vira_erro_no_fluxo() {
    let server = BenchServer::start();
    server.route_corrupt_after("/quebra", "20 text/gemini", b"comeco do corpo");
    let port = porta_isolada();
    let mut response = fetch(&port, &server.url("/quebra")).unwrap();
    let erro = response.body.collect().unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn corpo_grande_chega_em_pedacos_de_16_kib() {
    let corpo = vec![b'x'; 40_000];
    let server = BenchServer::start();
    server.route("/grande", "20 application/octet-stream", &corpo);
    let port = porta_isolada();
    let mut response = fetch(&port, &server.url("/grande")).unwrap();
    let primeiro = response.body.next_chunk().unwrap().unwrap();
    assert_eq!(primeiro.len(), 16 * 1024);
    let mut total = primeiro.len();
    while let Some(pedaco) = response.body.next_chunk() {
        let pedaco = pedaco.unwrap();
        assert!(pedaco.len() <= 16 * 1024, "pedaço maior que 16 KiB");
        total += pedaco.len();
    }
    assert_eq!(total, corpo.len());
}

#[test]
fn servidor_que_fecha_sem_responder_e_erro_de_protocolo() {
    let server = BenchServer::start();
    server.route_hangup("/mudo");
    let port = porta_isolada();
    let erro = fetch(&port, &server.url("/mudo")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn conexao_recusada_e_erro_de_protocolo() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let porta_morta = listener.local_addr().unwrap().port();
    drop(listener);
    let port = porta_isolada();
    let erro = fetch(&port, &format!("gemini://127.0.0.1:{porta_morta}/pagina")).unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn pedido_no_fio_e_a_url_crua() {
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo");
    let port = porta_isolada();
    let _ = fetch(&port, &server.url("/pagina")).unwrap();
    assert_eq!(server.requests(), vec![server.url("/pagina")]);
}

#[test]
fn metodo_diferente_de_get_e_recusado_no_adaptador() {
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo");
    let port = porta_isolada();
    let request = Request::new(&server.url("/pagina"))
        .unwrap()
        .with_method(Method::Post);
    let erro = port.fetch(&request).unwrap_err();
    assert_eq!(erro.code(), "ERR_UNSUPPORTED_METHOD");
    assert!(server.requests().is_empty());
}

#[test]
fn corpo_no_pedido_e_recusado_no_adaptador() {
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo");
    let port = porta_isolada();
    let request = Request::new(&server.url("/pagina"))
        .unwrap()
        .with_body(b"dados".to_vec());
    let erro = port.fetch(&request).unwrap_err();
    assert_eq!(erro.code(), "ERR_UNSUPPORTED_METHOD");
    assert!(server.requests().is_empty());
}

#[test]
fn host_vazio_e_url_invalida() {
    let port = porta_isolada();
    let erro = fetch(&port, "gemini:///caminho").unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn porta_nao_numerica_e_url_invalida() {
    let port = porta_isolada();
    let erro = fetch(&port, "gemini://127.0.0.1:abc/pagina").unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn binario_entrega_o_corpo_e_sai_zero() {
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"# Ola\nmundo gemini");
    let output = Command::new(env!("CARGO_BIN_EXE_caracol"))
        .env("XDG_DATA_HOME", xdg_isolado())
        .arg(server.url("/pagina"))
        .output()
        .expect("o binário caracol deve rodar");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"# Ola\nmundo gemini");
}

#[test]
fn binario_com_menos_i_mostra_status_e_mime() {
    let server = BenchServer::start();
    server.route("/pagina", "20 text/gemini", b"corpo");
    let output = Command::new(env!("CARGO_BIN_EXE_caracol"))
        .env("XDG_DATA_HOME", xdg_isolado())
        .arg("-i")
        .arg(server.url("/pagina"))
        .output()
        .expect("o binário caracol deve rodar");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout, "20\ncontent-type: text/gemini\n\ncorpo");
}

#[test]
fn binario_status_51_sai_9_com_erro_nomeado() {
    let server = BenchServer::start();
    server.route("/sumiu", "51 pagina nao encontrada", b"");
    let output = Command::new(env!("CARGO_BIN_EXE_caracol"))
        .env("XDG_DATA_HOME", xdg_isolado())
        .arg(server.url("/sumiu"))
        .output()
        .expect("o binário caracol deve rodar");
    assert_eq!(output.status.code(), Some(9));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("ERR_PROTOCOL"), "stderr: {stderr}");
    assert!(stderr.contains("pagina nao encontrada"), "stderr: {stderr}");
}
