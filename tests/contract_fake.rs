//! Suíte de contrato da porta, rodada contra o adaptador fake.
//! Os adaptadores reais (#5, #9) rodam a mesma suíte.

use caracol::contract;
use caracol::core::Request;
use caracol::fake::{FakePort, FakeResponse};
use caracol::port::ProtocolPort;

fn fake_com_rota() -> FakePort {
    let mut fake = FakePort::new();
    fake.route_with_headers(
        "gemini://capsula.exemplo/pagina",
        20,
        &[("content-type", "text/gemini")],
        b"# Ola\nmundo",
    );
    fake
}

#[test]
fn contrato_corpo_integro_e_na_ordem() {
    let fake = fake_com_rota();
    contract::assert_body_intact(&fake, "gemini://capsula.exemplo/pagina", b"# Ola\nmundo");
}

#[test]
fn contrato_corpo_em_pedacos_chega_integro() {
    let mut fake = FakePort::new().with_chunk_size(3);
    fake.route("ipfs://bafyexemplo/blob", 200, b"0123456789");
    contract::assert_body_intact(&fake, "ipfs://bafyexemplo/blob", b"0123456789");
}

#[test]
fn contrato_status_e_headers_como_vieram() {
    let fake = fake_com_rota();
    contract::assert_status_and_header(
        &fake,
        "gemini://capsula.exemplo/pagina",
        20,
        "Content-Type",
        "text/gemini",
    );
}

#[test]
fn contrato_porta_nao_segue_redirect_sozinha() {
    let mut fake = FakePort::new();
    fake.route_with_headers(
        "gemini://capsula.exemplo/velha",
        30,
        &[("location", "gemini://capsula.exemplo/nova")],
        b"",
    );
    contract::assert_port_does_not_follow_redirects(
        &fake,
        "gemini://capsula.exemplo/velha",
        "gemini://capsula.exemplo/nova",
    );
}

#[test]
fn contrato_erro_do_adaptador_propaga_com_codigo() {
    let fake = FakePort::new();
    contract::assert_error_code(&fake, "gemini://nada.exemplo/", "ERR_PROTOCOL");
}

#[test]
fn fake_fatiamento_e_observavel_nos_pedacos() {
    let mut fake = FakePort::new().with_chunk_size(3);
    fake.route("ipfs://bafyexemplo/blob", 200, b"0123456789");
    let req = Request::new("ipfs://bafyexemplo/blob").unwrap();
    let mut resp = fake.fetch(&req).unwrap();
    let mut tamanhos: Vec<usize> = Vec::new();
    for _ in 0..10 {
        match resp.body.next_chunk() {
            Some(pedaco) => tamanhos.push(pedaco.unwrap().len()),
            None => break,
        }
    }
    assert_eq!(tamanhos, vec![3, 3, 3, 1]);
}

#[test]
fn fake_rota_unica_repete_em_buscas_seguidas() {
    let mut fake = FakePort::new();
    fake.route("gemini://capsula.exemplo/sempre", 20, b"de novo");
    let req = Request::new("gemini://capsula.exemplo/sempre").unwrap();
    for _ in 0..2 {
        let mut resp = fake.fetch(&req).unwrap();
        assert_eq!(resp.body.collect().unwrap(), b"de novo");
    }
}

// Meta-testes: a suíte de contrato tem que **falhar** diante de um
// adaptador que viola o contrato — senão ela não prova nada.

#[test]
#[should_panic]
fn contrato_detecta_corpo_divergente() {
    let fake = fake_com_rota();
    contract::assert_body_intact(&fake, "gemini://capsula.exemplo/pagina", b"corpo errado");
}

#[test]
#[should_panic]
fn contrato_detecta_status_divergente() {
    let fake = fake_com_rota();
    contract::assert_status_and_header(
        &fake,
        "gemini://capsula.exemplo/pagina",
        99,
        "Content-Type",
        "text/gemini",
    );
}

#[test]
#[should_panic]
fn contrato_detecta_quem_nao_devolve_redirect() {
    let fake = fake_com_rota();
    contract::assert_port_does_not_follow_redirects(
        &fake,
        "gemini://capsula.exemplo/pagina",
        "gemini://capsula.exemplo/outra",
    );
}

#[test]
#[should_panic]
fn contrato_detecta_erro_ausente() {
    let fake = fake_com_rota();
    contract::assert_error_code(&fake, "gemini://capsula.exemplo/pagina", "ERR_PROTOCOL");
}

#[test]
#[should_panic]
fn contrato_detecta_input_ausente() {
    // A rota responde 20 e a asserção espera um pedido de input:
    // sem o pânico, a asserção de contrato do #6 não prova nada
    // (mutante dela substituída por () escapou na rodada 1).
    let fake = fake_com_rota();
    contract::assert_input_required(&fake, "gemini://capsula.exemplo/pagina", false);
}

#[test]
fn fake_registra_os_pedidos_recebidos() {
    let fake = fake_com_rota();
    let req = Request::new("gemini://capsula.exemplo/pagina").unwrap();
    let _ = fake.fetch(&req).unwrap();
    let registrados = fake.requests();
    assert_eq!(registrados.len(), 1);
    assert_eq!(
        registrados[0].url.as_str(),
        "gemini://capsula.exemplo/pagina"
    );
}

#[test]
fn fake_fila_de_respostas_segue_a_ordem() {
    let mut fake = FakePort::new();
    fake.route_queue(
        "gemini://capsula.exemplo/x",
        vec![
            FakeResponse::new(30, &[("location", "gemini://capsula.exemplo/y")], b""),
            FakeResponse::new(20, &[], b"fim"),
        ],
    );
    let req = Request::new("gemini://capsula.exemplo/x").unwrap();
    let primeira = fake.fetch(&req).unwrap();
    assert_eq!(primeira.status, 30);
    let segunda = fake.fetch(&req).unwrap();
    assert_eq!(segunda.status, 20);
}
