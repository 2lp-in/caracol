//! A política de input do núcleo (ticket #6) contra uma porta
//! de bancada de testes em memória: responder é do núcleo, e a
//! prova aqui é do laço — a URL que recebe a resposta, a
//! resposta única e os tetos.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

use caracol::core::{BodyStream, Request, Response};
use caracol::error::CaracolError;
use caracol::input::InputPolicy;
use caracol::port::ProtocolPort;
use caracol::redirect::RedirectPolicy;

/// Desfecho programado de uma rota da porta de bancada.
enum Outcome {
    Respond {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    Fail(CaracolError),
}

/// Porta em memória: rotas URL → fila de desfechos, e o registro
/// das URLs pedidas, em ordem.
struct StubPort {
    routes: RefCell<HashMap<String, VecDeque<Outcome>>>,
    requests: RefCell<Vec<String>>,
}

impl StubPort {
    fn new() -> StubPort {
        StubPort {
            routes: RefCell::new(HashMap::new()),
            requests: RefCell::new(Vec::new()),
        }
    }

    fn route(&self, url: &str, outcome: Outcome) {
        self.routes
            .borrow_mut()
            .entry(url.to_string())
            .or_default()
            .push_back(outcome);
    }

    fn respond(&self, url: &str, status: u16, body: &[u8]) {
        self.route(
            url,
            Outcome::Respond {
                status,
                headers: Vec::new(),
                body: body.to_vec(),
            },
        );
    }

    fn redirect(&self, url: &str, location: &str) {
        self.route(
            url,
            Outcome::Respond {
                status: 30,
                headers: vec![("location".to_string(), location.to_string())],
                body: Vec::new(),
            },
        );
    }

    fn pede_input(&self, url: &str, sensitive: bool) {
        self.route(
            url,
            Outcome::Fail(CaracolError::InputRequired {
                prompt: "responda:".to_string(),
                sensitive,
            }),
        );
    }

    fn requests(&self) -> Vec<String> {
        self.requests.borrow().clone()
    }
}

impl ProtocolPort for StubPort {
    fn fetch(&self, request: &Request) -> Result<Response, CaracolError> {
        self.requests
            .borrow_mut()
            .push(request.url.as_str().to_string());
        let outcome = self
            .routes
            .borrow_mut()
            .get_mut(request.url.as_str())
            .and_then(VecDeque::pop_front)
            .ok_or_else(|| CaracolError::Protocol {
                message: format!("stub: rota não programada: {}", request.url.as_str()),
            })?;
        match outcome {
            Outcome::Respond {
                status,
                headers,
                body,
            } => Ok(Response::new(
                status,
                headers,
                BodyStream::from_bytes(body, usize::MAX),
            )),
            Outcome::Fail(error) => Err(error),
        }
    }
}

fn policy(input: Option<&str>) -> InputPolicy {
    InputPolicy {
        input: input.map(str::to_string),
        redirects: RedirectPolicy::default(),
    }
}

fn corpo(response: &mut Response) -> Vec<u8> {
    response.body.collect().unwrap()
}

#[test]
fn responde_10_na_url_respondida() {
    let port = StubPort::new();
    port.pede_input("gemini://capsula/busca", false);
    port.respond("gemini://capsula/busca?tempo%20bom", 20, b"achou");
    let request = Request::new("gemini://capsula/busca").unwrap();
    let mut response = policy(Some("tempo bom")).follow(&port, &request).unwrap();
    assert_eq!(corpo(&mut response), b"achou");
    assert_eq!(
        port.requests(),
        [
            "gemini://capsula/busca",
            "gemini://capsula/busca?tempo%20bom"
        ]
    );
}

#[test]
fn responde_11_sensivel_do_mesmo_jeito() {
    let port = StubPort::new();
    port.pede_input("gemini://capsula/segredo", true);
    port.respond("gemini://capsula/segredo?senha%20boa", 20, b"dentro");
    let request = Request::new("gemini://capsula/segredo").unwrap();
    let mut response = policy(Some("senha boa")).follow(&port, &request).unwrap();
    assert_eq!(corpo(&mut response), b"dentro");
    assert_eq!(port.requests().len(), 2);
}

#[test]
fn sem_input_o_erro_propaga_sem_segundo_pedido() {
    let port = StubPort::new();
    port.pede_input("gemini://capsula/busca", false);
    let request = Request::new("gemini://capsula/busca").unwrap();
    let erro = policy(None).follow(&port, &request).unwrap_err();
    assert_eq!(erro.code(), "ERR_INPUT_REQUIRED");
    assert_eq!(port.requests().len(), 1);
}

#[test]
fn resposta_e_unica_10_repetido_propaga_o_erro() {
    let port = StubPort::new();
    port.pede_input("gemini://capsula/busca", false);
    port.pede_input("gemini://capsula/busca?de%20novo", false);
    let request = Request::new("gemini://capsula/busca").unwrap();
    let erro = policy(Some("de novo")).follow(&port, &request).unwrap_err();
    assert_eq!(erro.code(), "ERR_INPUT_REQUIRED");
    assert_eq!(port.requests().len(), 2);
}

#[test]
fn redirect_antes_do_10_responde_na_url_final() {
    let port = StubPort::new();
    port.redirect("gemini://capsula/a", "gemini://capsula/b");
    port.pede_input("gemini://capsula/b", false);
    port.respond("gemini://capsula/b?x", 20, b"fim");
    let request = Request::new("gemini://capsula/a").unwrap();
    let mut response = policy(Some("x")).follow(&port, &request).unwrap();
    assert_eq!(corpo(&mut response), b"fim");
    assert_eq!(
        port.requests(),
        [
            "gemini://capsula/a",
            "gemini://capsula/b",
            "gemini://capsula/b?x"
        ]
    );
}

#[test]
fn redirect_depois_da_resposta_segue_pela_politica() {
    let port = StubPort::new();
    port.pede_input("gemini://capsula/a", false);
    port.redirect("gemini://capsula/a?x", "gemini://capsula/fim");
    port.respond("gemini://capsula/fim", 20, b"chegou");
    let request = Request::new("gemini://capsula/a").unwrap();
    let mut response = policy(Some("x")).follow(&port, &request).unwrap();
    assert_eq!(corpo(&mut response), b"chegou");
    assert_eq!(port.requests().len(), 3);
}

#[test]
fn teto_da_url_respondida_barra_antes_do_segundo_pedido() {
    let port = StubPort::new();
    port.pede_input("gemini://capsula/busca", false);
    let request = Request::new("gemini://capsula/busca").unwrap();
    let valor = "a".repeat(2000);
    let erro = policy(Some(&valor)).follow(&port, &request).unwrap_err();
    assert_eq!(erro.code(), "ERR_INPUT_TOO_LONG");
    assert_eq!(port.requests().len(), 1);
}

#[test]
fn teto_de_redirects_vale_tambem_com_input() {
    let port = StubPort::new();
    port.redirect("gemini://capsula/laco", "gemini://capsula/laco");
    port.redirect("gemini://capsula/laco", "gemini://capsula/laco");
    port.redirect("gemini://capsula/laco", "gemini://capsula/laco");
    let request = Request::new("gemini://capsula/laco").unwrap();
    let policy = InputPolicy {
        input: Some("x".to_string()),
        redirects: RedirectPolicy { max_redirects: 2 },
    };
    let erro = policy.follow(&port, &request).unwrap_err();
    assert_eq!(erro.code(), "ERR_TOO_MANY_REDIRECTS");
}

#[test]
fn resposta_nao_consome_degrau_de_redirect() {
    // Com o teto em zero, redirect é recusado, mas a resposta
    // ao 10/11 não é redirect: ela acontece e o pedido
    // respondido é buscado.
    let port = StubPort::new();
    port.pede_input("gemini://capsula/busca", false);
    port.respond("gemini://capsula/busca?x", 20, b"achou");
    let request = Request::new("gemini://capsula/busca").unwrap();
    let policy = InputPolicy {
        input: Some("x".to_string()),
        redirects: RedirectPolicy { max_redirects: 0 },
    };
    let mut response = policy.follow(&port, &request).unwrap();
    assert_eq!(corpo(&mut response), b"achou");
    assert_eq!(port.requests().len(), 2);
}

#[test]
fn redirect_com_teto_zero_e_recusado_mesmo_com_input() {
    let port = StubPort::new();
    port.redirect("gemini://capsula/a", "gemini://capsula/b");
    let request = Request::new("gemini://capsula/a").unwrap();
    let policy = InputPolicy {
        input: Some("x".to_string()),
        redirects: RedirectPolicy { max_redirects: 0 },
    };
    let erro = policy.follow(&port, &request).unwrap_err();
    assert_eq!(erro.code(), "ERR_TOO_MANY_REDIRECTS");
    assert_eq!(port.requests().len(), 1);
}

#[test]
fn sem_pedido_de_input_a_politica_e_so_redirect() {
    let port = StubPort::new();
    port.respond("gemini://capsula/pagina", 20, b"direto");
    let request = Request::new("gemini://capsula/pagina").unwrap();
    let mut response = policy(Some("sem uso")).follow(&port, &request).unwrap();
    assert_eq!(corpo(&mut response), b"direto");
    assert_eq!(port.requests().len(), 1);
}
