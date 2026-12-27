//! Registro de esquemas: classificação e despacho pela porta.

use caracol::core::Request;
use caracol::fake::FakePort;
use caracol::registry::{Registry, SchemeClass, classify};

#[test]
fn classifica_esquemas_da_v1() {
    assert_eq!(classify("gemini"), SchemeClass::V1);
    assert_eq!(classify("ipfs"), SchemeClass::V1);
    assert_eq!(classify("ipns"), SchemeClass::V1);
}

#[test]
fn classifica_hyper_como_futuro_da_fase_2() {
    assert_eq!(classify("hyper"), SchemeClass::Future { phase: 2 });
}

#[test]
fn classifica_desconhecido() {
    assert_eq!(classify("gopher"), SchemeClass::Unknown);
    assert_eq!(classify("dat"), SchemeClass::Unknown);
    assert_eq!(classify(""), SchemeClass::Unknown);
}

#[test]
fn despacho_para_esquema_desconhecido_e_err_unknown_scheme() {
    let registry = Registry::new();
    let req = Request::new("gopher://exemplo/").unwrap();
    let erro = registry.dispatch(&req).unwrap_err();
    assert_eq!(erro.code(), "ERR_UNKNOWN_SCHEME");
}

#[test]
fn despacho_para_hyper_e_err_not_in_v1() {
    let registry = Registry::new();
    let req = Request::new("hyper://exemplo/").unwrap();
    let erro = registry.dispatch(&req).unwrap_err();
    assert_eq!(erro.code(), "ERR_NOT_IN_V1");
}

#[test]
fn despacho_para_v1_sem_adaptador_e_err_no_adapter() {
    let registry = Registry::new();
    let req = Request::new("gemini://capsula.exemplo/").unwrap();
    let erro = registry.dispatch(&req).unwrap_err();
    assert_eq!(erro.code(), "ERR_NO_ADAPTER");
}

#[test]
fn despacho_para_v1_com_adaptador_devolve_a_resposta() {
    let mut fake = FakePort::new();
    fake.route("gemini://capsula.exemplo/", 20, b"texto/gemini");
    let mut registry = Registry::new();
    registry.register("gemini", Box::new(fake));
    let req = Request::new("gemini://capsula.exemplo/").unwrap();
    let mut resp = registry.dispatch(&req).unwrap();
    assert_eq!(resp.status, 20);
    assert_eq!(resp.body.collect().unwrap(), b"texto/gemini");
}

#[test]
fn despacho_nao_confunde_esquemas_registrados() {
    let mut fake_ipfs = FakePort::new();
    fake_ipfs.route("ipfs://bafyexemplo/", 200, b"conteudo");
    let mut registry = Registry::new();
    registry.register("ipfs", Box::new(fake_ipfs));
    let req = Request::new("gemini://capsula.exemplo/").unwrap();
    let erro = registry.dispatch(&req).unwrap_err();
    assert_eq!(erro.code(), "ERR_NO_ADAPTER");
}
