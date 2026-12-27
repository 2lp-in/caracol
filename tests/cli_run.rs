//! Execução da CLI contra o adaptador fake: montagem do pedido,
//! recusa explícita de método, saída (corpo, `-i`, `-v`), redirects
//! e códigos de saída por classe de erro.

use std::io::Write;

use caracol::cli::{build_request, execute, parse_args, Parsed};
use caracol::core::{BodyStream, Method, Request, Response};
use caracol::error::CaracolError;
use caracol::fake::FakePort;
use caracol::port::ProtocolPort;
use caracol::registry::Registry;

fn args(valores: &[&str]) -> Vec<String> {
    valores.iter().map(|v| v.to_string()).collect()
}

fn options(valores: &[&str]) -> caracol::cli::Options {
    match parse_args(&args(valores)) {
        Ok(Parsed::Run(options)) => options,
        outro => panic!("esperava Parsed::Run, veio {outro:?}"),
    }
}

fn registry_com_fake(fake: FakePort) -> Registry {
    let mut registry = Registry::new();
    registry.register("gemini", Box::new(fake));
    registry
}

fn roda(
    valores: &[&str],
    registry: &Registry,
) -> (i32, Vec<u8>, String) {
    let options = options(valores);
    let mut corpo: Vec<u8> = Vec::new();
    let mut diag: Vec<u8> = Vec::new();
    let code = execute(&options, registry, &mut corpo, &mut diag);
    (
        code,
        corpo,
        String::from_utf8(diag).expect("diagnóstico deve ser texto"),
    )
}

#[test]
fn pedido_padrao_e_get_sem_corpo() {
    let request = build_request(&options(&["gemini://a.exemplo/"])).unwrap();
    assert_eq!(request.method, Method::Get);
    assert_eq!(request.body, None);
    assert!(request.headers.is_empty());
}

#[test]
fn dados_implicam_post_na_montagem() {
    let request = build_request(&options(&["-d", "x=1", "foo://a.exemplo/"])).unwrap();
    assert_eq!(request.method, Method::Post);
    assert_eq!(request.body.as_deref(), Some(b"x=1".as_slice()));
}

#[test]
fn headers_chegam_ao_pedido_e_agente_substitui_user_agent() {
    let request = build_request(&options(&[
        "-H",
        "X-Teste: sim",
        "-H",
        "User-Agent: velho",
        "-A",
        "Novo/2.0",
        "gemini://a.exemplo/",
    ]))
    .unwrap();
    assert_eq!(request.header("x-teste"), Some("sim"));
    assert_eq!(request.header("user-agent"), Some("Novo/2.0"));
    let agentes: Vec<_> = request
        .headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("user-agent"))
        .collect();
    assert_eq!(agentes.len(), 1);
}

#[test]
fn metodo_diferente_de_get_e_recusado_pros_esquemas_da_v1() {
    for valores in [
        vec!["-X", "POST", "gemini://a.exemplo/"],
        vec!["-X", "HEAD", "gemini://a.exemplo/"],
        vec!["-d", "x=1", "ipfs://bafyexemplo"],
        vec!["-X", "GET", "-d", "x=1", "ipns://nome.exemplo/"],
    ] {
        let erro = build_request(&options(&valores)).unwrap_err();
        assert_eq!(erro.code(), "ERR_UNSUPPORTED_METHOD", "caso {valores:?}");
        assert_eq!(erro.exit_code(), 8, "caso {valores:?}");
    }
}

#[test]
fn recusa_acontece_antes_do_despacho() {
    let mut fake = FakePort::new();
    fake.route("gemini://a.exemplo/", 20, b"nunca");
    let registry = registry_com_fake(fake);
    let (code, corpo, diag) = roda(&["-X", "POST", "gemini://a.exemplo/"], &registry);
    assert_eq!(code, 8);
    assert!(corpo.is_empty());
    assert!(diag.contains("ERR_UNSUPPORTED_METHOD"), "diag: {diag}");
}

#[test]
fn get_explicito_passa_pela_recusa() {
    let mut fake = FakePort::new();
    fake.route("gemini://a.exemplo/", 20, b"passou");
    let registry = registry_com_fake(fake);
    let (code, corpo, _) = roda(&["-X", "GET", "gemini://a.exemplo/"], &registry);
    assert_eq!(code, 0);
    assert_eq!(corpo, b"passou");
}

#[test]
fn corpo_vai_pro_destino_e_diag_fica_limpo() {
    let mut fake = FakePort::new();
    fake.route("gemini://a.exemplo/", 20, b"# Ola\nmundo");
    let registry = registry_com_fake(fake);
    let (code, corpo, diag) = roda(&["gemini://a.exemplo/"], &registry);
    assert_eq!(code, 0);
    assert_eq!(corpo, b"# Ola\nmundo");
    assert_eq!(diag, "");
}

#[test]
fn corpo_binario_chega_intacto() {
    let bytes: Vec<u8> = (0u8..=255).collect();
    let mut fake = FakePort::new().with_chunk_size(7);
    fake.route("gemini://a.exemplo/blob", 20, &bytes);
    let registry = registry_com_fake(fake);
    let (code, corpo, _) = roda(&["gemini://a.exemplo/blob"], &registry);
    assert_eq!(code, 0);
    assert_eq!(corpo, bytes);
}

#[test]
fn include_escreve_status_e_headers_antes_do_corpo() {
    let mut fake = FakePort::new();
    fake.route_with_headers(
        "gemini://a.exemplo/",
        20,
        &[("content-type", "text/gemini")],
        b"corpo",
    );
    let registry = registry_com_fake(fake);
    let (code, corpo, _) = roda(&["-i", "gemini://a.exemplo/"], &registry);
    assert_eq!(code, 0);
    assert_eq!(corpo, b"20\ncontent-type: text/gemini\n\ncorpo");
}

#[test]
fn verbose_escreve_diagnostico_no_stderr_sem_sujar_o_corpo() {
    let mut fake = FakePort::new();
    fake.route("gemini://a.exemplo/", 20, b"limpo");
    let registry = registry_com_fake(fake);
    let (code, corpo, diag) = roda(&["-v", "gemini://a.exemplo/"], &registry);
    assert_eq!(code, 0);
    assert_eq!(corpo, b"limpo");
    assert!(diag.contains("> GET gemini://a.exemplo/"), "diag: {diag}");
    assert!(diag.contains("< 20"), "diag: {diag}");
}

#[test]
fn headers_e_agente_chegam_ao_adaptador() {
    // O fake guarda os pedidos recebidos: confere o que a montagem
    // do pedido entregou à porta.
    let mut fake = FakePort::new();
    fake.route("gemini://a.exemplo/", 20, b"ok");
    let request = build_request(&options(&[
        "-H",
        "X-Teste: sim",
        "-A",
        "Agente/1.0",
        "gemini://a.exemplo/",
    ]))
    .unwrap();
    fake.fetch(&request).unwrap();
    let recebidos = fake.requests();
    assert_eq!(recebidos.len(), 1);
    assert_eq!(recebidos[0].header("x-teste"), Some("sim"));
    assert_eq!(recebidos[0].header("user-agent"), Some("Agente/1.0"));
}

#[test]
fn esquema_da_v1_sem_adaptador_e_err_no_adapter() {
    let registry = Registry::new();
    let (code, corpo, diag) = roda(&["gemini://a.exemplo/"], &registry);
    assert_eq!(code, 6);
    assert!(corpo.is_empty());
    assert!(diag.contains("ERR_NO_ADAPTER"), "diag: {diag}");
}

#[test]
fn esquema_desconhecido_e_err_unknown_scheme() {
    let registry = Registry::new();
    let (code, _, diag) = roda(&["gopher://a.exemplo/"], &registry);
    assert_eq!(code, 4);
    assert!(diag.contains("ERR_UNKNOWN_SCHEME"), "diag: {diag}");
}

#[test]
fn hyper_e_err_not_in_v1() {
    let registry = Registry::new();
    let (code, _, diag) = roda(&["hyper://a.exemplo/"], &registry);
    assert_eq!(code, 5);
    assert!(diag.contains("ERR_NOT_IN_V1"), "diag: {diag}");
}

#[test]
fn url_malformada_e_err_invalid_url() {
    let registry = Registry::new();
    let (code, _, diag) = roda(&["sem-esquema"], &registry);
    assert_eq!(code, 3);
    assert!(diag.contains("ERR_INVALID_URL"), "diag: {diag}");
}

#[test]
fn redirect_e_seguido_ate_o_destino() {
    let mut fake = FakePort::new();
    fake.route_with_headers(
        "gemini://a.exemplo/velho",
        30,
        &[("location", "gemini://a.exemplo/novo")],
        b"",
    );
    fake.route("gemini://a.exemplo/novo", 20, b"destino");
    let registry = registry_com_fake(fake);
    let (code, corpo, _) = roda(&["gemini://a.exemplo/velho"], &registry);
    assert_eq!(code, 0);
    assert_eq!(corpo, b"destino");
}

#[test]
fn redirect_alem_do_teto_e_err_too_many_redirects() {
    let mut fake = FakePort::new();
    fake.route_with_headers(
        "gemini://a.exemplo/velho",
        30,
        &[("location", "gemini://a.exemplo/novo")],
        b"",
    );
    fake.route("gemini://a.exemplo/novo", 20, b"destino");
    let registry = registry_com_fake(fake);
    let (code, corpo, diag) = roda(
        &["--max-redirects", "0", "gemini://a.exemplo/velho"],
        &registry,
    );
    assert_eq!(code, 7);
    assert!(corpo.is_empty());
    assert!(diag.contains("ERR_TOO_MANY_REDIRECTS"), "diag: {diag}");
}

/// Porta que entrega dois bytes e falha no meio do corpo.
struct PortaQueFalhaNoMeio;

impl ProtocolPort for PortaQueFalhaNoMeio {
    fn fetch(&self, _request: &Request) -> Result<Response, CaracolError> {
        Ok(Response::new(
            20,
            Vec::new(),
            BodyStream::from_chunks(vec![
                Ok(b"ab".to_vec()),
                Err(CaracolError::Protocol {
                    message: "falha simulada no meio do corpo".to_string(),
                }),
            ]),
        ))
    }
}

#[test]
fn erro_no_meio_do_corpo_preserva_o_que_ja_saiu() {
    let mut registry = Registry::new();
    registry.register("gemini", Box::new(PortaQueFalhaNoMeio));
    let (code, corpo, diag) = roda(&["gemini://a.exemplo/"], &registry);
    assert_eq!(code, 9);
    assert_eq!(corpo, b"ab");
    assert!(diag.contains("ERR_PROTOCOL"), "diag: {diag}");
}

/// Destino que recusa qualquer escrita.
struct DestinoQuebrado;

impl Write for DestinoQuebrado {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "destino simulado quebrado",
        ))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn falha_de_escrita_no_destino_e_err_io() {
    let mut fake = FakePort::new();
    fake.route("gemini://a.exemplo/", 20, b"corpo");
    let registry = registry_com_fake(fake);
    let options = options(&["gemini://a.exemplo/"]);
    let mut destino = DestinoQuebrado;
    let mut diag: Vec<u8> = Vec::new();
    let code = execute(&options, &registry, &mut destino, &mut diag);
    assert_eq!(code, 10);
    let diag = String::from_utf8(diag).unwrap();
    assert!(diag.contains("ERR_IO"), "diag: {diag}");
}
