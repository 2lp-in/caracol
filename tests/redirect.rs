//! Política de redirects do núcleo, sobre a porta.

use caracol::core::Request;
use caracol::fake::{FakePort, FakeResponse};
use caracol::redirect::RedirectPolicy;

fn redirect_para(destino: &str) -> FakeResponse {
    FakeResponse::new(30, &[("location", destino)], b"")
}

#[test]
fn resposta_comum_passa_direto() {
    let mut fake = FakePort::new();
    fake.route("gemini://a.exemplo/", 20, b"ok");
    let req = Request::new("gemini://a.exemplo/").unwrap();
    let mut resp = RedirectPolicy::default().follow(&fake, &req).unwrap();
    assert_eq!(resp.status, 20);
    assert_eq!(resp.body.collect().unwrap(), b"ok");
}

#[test]
fn segue_um_redirect() {
    let mut fake = FakePort::new();
    fake.route_queue(
        "gemini://a.exemplo/velha",
        vec![redirect_para("gemini://a.exemplo/nova")],
    );
    fake.route("gemini://a.exemplo/nova", 20, b"nova");
    let req = Request::new("gemini://a.exemplo/velha").unwrap();
    let mut resp = RedirectPolicy::default().follow(&fake, &req).unwrap();
    assert_eq!(resp.status, 20);
    assert_eq!(resp.body.collect().unwrap(), b"nova");
}

#[test]
fn segue_cadeia_ate_o_destino() {
    let mut fake = FakePort::new();
    fake.route_queue(
        "gemini://a.exemplo/1",
        vec![redirect_para("gemini://a.exemplo/2")],
    );
    fake.route_queue(
        "gemini://a.exemplo/2",
        vec![redirect_para("gemini://a.exemplo/3")],
    );
    fake.route("gemini://a.exemplo/3", 20, b"fim");
    let req = Request::new("gemini://a.exemplo/1").unwrap();
    let resp = RedirectPolicy::default().follow(&fake, &req).unwrap();
    assert_eq!(resp.status, 20);
}

#[test]
fn laco_de_redirects_estoura_no_teto_padrao() {
    // A fila tem redirects de sobra e um 20 no fim: a política certa
    // estoura no teto (5) **antes** de chegar no 20; uma política que
    // não contasse seguiria até o 20 e devolveria Ok — sem pendurar.
    let mut fila: Vec<FakeResponse> = (0..7)
        .map(|_| redirect_para("gemini://a.exemplo/laco"))
        .collect();
    fila.push(FakeResponse::new(20, &[], b"tarde demais"));
    let mut fake = FakePort::new();
    fake.route_queue("gemini://a.exemplo/laco", fila);
    let req = Request::new("gemini://a.exemplo/laco").unwrap();
    let erro = RedirectPolicy::default().follow(&fake, &req).unwrap_err();
    assert_eq!(erro.code(), "ERR_TOO_MANY_REDIRECTS");
    assert_eq!(fake.requests().len(), 6);
}

#[test]
fn teto_customizado_vale() {
    let mut fake = FakePort::new();
    fake.route_queue(
        "gemini://a.exemplo/1",
        vec![redirect_para("gemini://a.exemplo/2")],
    );
    fake.route_queue(
        "gemini://a.exemplo/2",
        vec![redirect_para("gemini://a.exemplo/3")],
    );
    fake.route("gemini://a.exemplo/3", 20, b"fim");
    let politica = RedirectPolicy { max_redirects: 1 };
    let req = Request::new("gemini://a.exemplo/1").unwrap();
    let erro = politica.follow(&fake, &req).unwrap_err();
    assert_eq!(erro.code(), "ERR_TOO_MANY_REDIRECTS");
}

#[test]
fn status_de_redirect_sem_location_nao_e_redirect() {
    let mut fake = FakePort::new();
    fake.route("gemini://a.exemplo/estranha", 30, b"sem destino");
    let req = Request::new("gemini://a.exemplo/estranha").unwrap();
    let resp = RedirectPolicy::default().follow(&fake, &req).unwrap();
    assert_eq!(resp.status, 30);
}

#[test]
fn redirect_303_descarta_metodo_e_corpo() {
    let mut fake = FakePort::new();
    fake.route_queue(
        "gemini://a.exemplo/envia",
        vec![FakeResponse::new(
            303,
            &[("location", "gemini://a.exemplo/foi")],
            b"",
        )],
    );
    fake.route("gemini://a.exemplo/foi", 20, b"foi");
    let req = Request::new("gemini://a.exemplo/envia")
        .unwrap()
        .with_method(caracol::core::Method::Post)
        .with_body(b"dados".to_vec());
    let resp = RedirectPolicy::default().follow(&fake, &req).unwrap();
    assert_eq!(resp.status, 20);
    let registrados = fake.requests();
    assert_eq!(registrados.len(), 2);
    assert_eq!(registrados[1].method, caracol::core::Method::Get);
    assert_eq!(registrados[1].body, None);
}
