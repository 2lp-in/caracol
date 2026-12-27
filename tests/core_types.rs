//! Tipos do núcleo: Url, Method, Request e o modelo de erros.

use caracol::core::{BodyStream, Method, Request, Url};
use caracol::error::CaracolError;

#[test]
fn url_separa_esquema_e_resto() {
    let url = Url::parse("gemini://capsula.exemplo/caminho?x=1").unwrap();
    assert_eq!(url.scheme(), "gemini");
    assert_eq!(url.rest(), "capsula.exemplo/caminho?x=1");
    assert_eq!(url.as_str(), "gemini://capsula.exemplo/caminho?x=1");
}

#[test]
fn url_aceita_esquema_com_sinais_do_rfc() {
    let url = Url::parse("web+cal://exemplo/").unwrap();
    assert_eq!(url.scheme(), "web+cal");
}

#[test]
fn url_sem_separador_e_invalida() {
    let erro = Url::parse("gemini:capsula.exemplo").unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn url_sem_esquema_e_invalida() {
    let erro = Url::parse("://capsula.exemplo").unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn url_com_esquema_em_maiusculas_e_invalida() {
    let erro = Url::parse("GEMINI://capsula.exemplo").unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn url_vazia_e_invalida() {
    let erro = Url::parse("").unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn metodos_tem_forma_do_fio() {
    assert_eq!(Method::Get.as_str(), "GET");
    assert_eq!(Method::Head.as_str(), "HEAD");
    assert_eq!(Method::Post.as_str(), "POST");
    assert_eq!(Method::Put.as_str(), "PUT");
    assert_eq!(Method::Delete.as_str(), "DELETE");
}

#[test]
fn request_nova_e_get_sem_corpo() {
    let req = Request::new("ipfs://bafyexemplo/arquivo").unwrap();
    assert_eq!(req.method, Method::Get);
    assert_eq!(req.body, None);
    assert!(req.headers.is_empty());
    assert_eq!(req.url.scheme(), "ipfs");
}

#[test]
fn request_builder_ajusta_metodo_header_e_corpo() {
    let req = Request::new("gemini://capsula.exemplo/")
        .unwrap()
        .with_method(Method::Post)
        .with_header("X-Teste", "1")
        .with_body(b"corpo".to_vec());
    assert_eq!(req.method, Method::Post);
    assert_eq!(req.header("x-teste"), Some("1"));
    assert_eq!(req.body.as_deref(), Some(b"corpo".as_slice()));
}

#[test]
fn request_com_url_invalida_propaga_o_erro() {
    let erro = Request::new("sem-esquema").unwrap_err();
    assert_eq!(erro.code(), "ERR_INVALID_URL");
}

#[test]
fn erros_expoem_codigo_nomeado_no_display() {
    let erro = CaracolError::UnknownScheme {
        scheme: "gopher".to_string(),
    };
    assert_eq!(erro.code(), "ERR_UNKNOWN_SCHEME");
    assert!(erro.to_string().starts_with("ERR_UNKNOWN_SCHEME"));
    assert!(erro.to_string().contains("gopher"));
}

#[test]
fn body_stream_entrega_pedacos_em_ordem_e_depois_none() {
    let mut corpo =
        caracol::core::BodyStream::from_chunks(vec![Ok(b"ab".to_vec()), Ok(b"cd".to_vec())]);
    assert_eq!(corpo.next_chunk().unwrap().unwrap(), b"ab");
    assert_eq!(corpo.next_chunk().unwrap().unwrap(), b"cd");
    assert!(corpo.next_chunk().is_none());
}

#[test]
fn body_stream_collect_propaga_o_primeiro_erro() {
    let mut corpo = caracol::core::BodyStream::from_chunks(vec![
        Ok(b"ab".to_vec()),
        Err(CaracolError::Protocol {
            message: "falhou no meio".to_string(),
        }),
    ]);
    let erro = corpo.collect().unwrap_err();
    assert_eq!(erro.code(), "ERR_PROTOCOL");
}

#[test]
fn body_stream_debug_e_a_forma_curta() {
    let corpo = caracol::core::BodyStream::empty();
    assert_eq!(format!("{corpo:?}"), "BodyStream(..)");
}

#[test]
fn erro_not_in_v1_nomeia_a_fase() {
    let erro = CaracolError::NotInV1 {
        scheme: "hyper".to_string(),
        phase: 2,
    };
    assert_eq!(erro.code(), "ERR_NOT_IN_V1");
    assert!(erro.to_string().contains("hyper"));
    assert!(erro.to_string().contains('2'));
}

#[test]
fn fluxo_de_iterador_so_avanca_quando_pedido() {
    use std::cell::Cell;
    use std::rc::Rc;
    let avancos = Rc::new(Cell::new(0));
    let contador = Rc::clone(&avancos);
    let iter = (0..3).map(move |i| {
        contador.set(contador.get() + 1);
        Ok::<Vec<u8>, CaracolError>(vec![i])
    });
    let mut fluxo = BodyStream::from_iterator(iter);
    assert_eq!(avancos.get(), 0);
    assert_eq!(fluxo.next_chunk().unwrap().unwrap(), vec![0]);
    assert_eq!(avancos.get(), 1);
    assert_eq!(fluxo.collect().unwrap(), vec![1, 2]);
}
