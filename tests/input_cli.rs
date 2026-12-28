//! A flag `--input` na CLI (ticket #6): parsing nas duas
//! formas, erro de uso sem valor e os códigos de saída da
//! execução (0 respondido, 11 sem a flag, 12 teto da URL
//! respondida) — contra uma porta de bancada registrada sob
//! `gemini`, sem rede.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use caracol::cli::{CliError, Options, Parsed, execute, parse_args};
use caracol::core::{BodyStream, Request, Response};
use caracol::error::CaracolError;
use caracol::port::ProtocolPort;
use caracol::registry::Registry;

enum Outcome {
    Respond { status: u16, body: Vec<u8> },
    Fail(CaracolError),
}

struct StubPort {
    routes: RefCell<HashMap<String, VecDeque<Outcome>>>,
}

impl StubPort {
    fn new() -> StubPort {
        StubPort {
            routes: RefCell::new(HashMap::new()),
        }
    }

    fn route(&self, url: &str, outcome: Outcome) {
        self.routes
            .borrow_mut()
            .entry(url.to_string())
            .or_default()
            .push_back(outcome);
    }
}

impl ProtocolPort for StubPort {
    fn fetch(&self, request: &Request) -> Result<Response, CaracolError> {
        let outcome = self
            .routes
            .borrow_mut()
            .get_mut(request.url.as_str())
            .and_then(VecDeque::pop_front)
            .ok_or_else(|| CaracolError::Protocol {
                message: format!("stub: rota não programada: {}", request.url.as_str()),
            })?;
        match outcome {
            Outcome::Respond { status, body } => Ok(Response::new(
                status,
                Vec::new(),
                BodyStream::from_bytes(body, usize::MAX),
            )),
            Outcome::Fail(error) => Err(error),
        }
    }
}

fn pede_input(sensitive: bool) -> Outcome {
    Outcome::Fail(CaracolError::InputRequired {
        prompt: "responda:".to_string(),
        sensitive,
    })
}

fn registry_com_stub(stub: StubPort) -> Registry {
    let mut registry = Registry::new();
    registry.register("gemini", Box::new(stub));
    registry
}

fn options(args: &[&str]) -> Options {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    match parse_args(&owned).unwrap() {
        Parsed::Run(options) => options,
        outro => panic!("esperava Run, veio {outro:?}"),
    }
}

fn roda(args: &[&str], registry: &Registry) -> (i32, Vec<u8>, String) {
    let options = options(args);
    let mut body: Vec<u8> = Vec::new();
    let mut diag: Vec<u8> = Vec::new();
    let code = execute(&options, registry, &mut body, &mut diag);
    (code, body, String::from_utf8(diag).unwrap())
}

#[test]
fn input_forma_separada_e_com_igual() {
    let separada = options(&["gemini://a.exemplo/", "--input", "maria"]);
    assert_eq!(separada.input.as_deref(), Some("maria"));
    let com_igual = options(&["gemini://a.exemplo/", "--input=maria"]);
    assert_eq!(com_igual.input.as_deref(), Some("maria"));
}

#[test]
fn input_ausente_e_none_por_padrao() {
    let padrao = options(&["gemini://a.exemplo/"]);
    assert_eq!(padrao.input, None);
}

#[test]
fn input_sem_valor_e_erro_de_uso_nomeando_a_flag() {
    let owned: Vec<String> = vec!["gemini://a.exemplo/".to_string(), "--input".to_string()];
    let erro = parse_args(&owned).unwrap_err();
    assert_eq!(erro.code(), "ERR_USAGE");
    match &erro {
        CliError::Usage(message) => {
            assert!(message.contains("--input"), "mensagem: {message}")
        }
        outro => panic!("esperava Usage, veio {outro:?}"),
    }
}

#[test]
fn ajuda_menciona_a_flag_input() {
    assert!(caracol::cli::HELP.contains("--input"));
}

#[test]
fn execucao_respondida_sai_zero() {
    let stub = StubPort::new();
    stub.route("gemini://capsula/busca", pede_input(false));
    stub.route(
        "gemini://capsula/busca?tempo%20bom",
        Outcome::Respond {
            status: 20,
            body: b"achou".to_vec(),
        },
    );
    let registry = registry_com_stub(stub);
    let (code, body, _) = roda(
        &["gemini://capsula/busca", "--input", "tempo bom"],
        &registry,
    );
    assert_eq!(code, 0);
    assert_eq!(body, b"achou");
}

#[test]
fn execucao_sem_input_sai_onze() {
    let stub = StubPort::new();
    stub.route("gemini://capsula/busca", pede_input(false));
    let registry = registry_com_stub(stub);
    let (code, _, diag) = roda(&["gemini://capsula/busca"], &registry);
    assert_eq!(code, 11);
    assert!(diag.contains("ERR_INPUT_REQUIRED"), "diag: {diag}");
}

#[test]
fn execucao_com_url_respondida_alem_do_teto_sai_doze() {
    let stub = StubPort::new();
    stub.route("gemini://capsula/busca", pede_input(true));
    let registry = registry_com_stub(stub);
    let valor = "a".repeat(2000);
    let (code, _, diag) = roda(&["gemini://capsula/busca", "--input", &valor], &registry);
    assert_eq!(code, 12);
    assert!(diag.contains("ERR_INPUT_TOO_LONG"), "diag: {diag}");
}
