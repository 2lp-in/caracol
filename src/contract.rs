//! Suíte de contrato da porta de protocolo.
//!
//! Funções de asserção genéricas sobre qualquer `ProtocolPort`.
//! O fake as passa agora (testes em `tests/contract_fake.rs`); os
//! adaptadores reais (#5 Gemini, #9 IPFS) rodam **esta mesma suíte**
//! contra si antes de serem aceitos.

use crate::core::Request;
use crate::port::ProtocolPort;

fn fetch_ok<P: ProtocolPort + ?Sized>(port: &P, url: &str) -> crate::core::Response {
    let request = Request::new(url).expect("URL do contrato deve ser válida");
    port.fetch(&request)
        .expect("fetch do contrato deve funcionar")
}

/// O corpo chega íntegro e na ordem, qualquer que seja o fatiamento.
pub fn assert_body_intact<P: ProtocolPort + ?Sized>(port: &P, url: &str, expected: &[u8]) {
    let mut response = fetch_ok(port, url);
    let body = response
        .body
        .collect()
        .expect("coleta do corpo não deve falhar");
    assert_eq!(body, expected, "corpo divergente para {url}");
}

/// Status e headers voltam exatamente como o adaptador os produziu.
pub fn assert_status_and_header<P: ProtocolPort + ?Sized>(
    port: &P,
    url: &str,
    status: u16,
    header_name: &str,
    header_value: &str,
) {
    let response = fetch_ok(port, url);
    assert_eq!(response.status, status, "status divergente para {url}");
    assert_eq!(
        response.header(header_name),
        Some(header_value),
        "header {header_name} divergente para {url}"
    );
}

/// A porta devolve o redirect cru: quem segue é a política do núcleo.
pub fn assert_port_does_not_follow_redirects<P: ProtocolPort + ?Sized>(
    port: &P,
    url: &str,
    expected_location: &str,
) {
    let response = fetch_ok(port, url);
    assert!(
        [30, 31, 301, 302, 303, 307, 308].contains(&response.status),
        "status {} não é de redirect para {url}",
        response.status
    );
    assert_eq!(
        response.header("location"),
        Some(expected_location),
        "Location divergente para {url}"
    );
}

/// O erro do adaptador propaga com o código nomeado, sem tradução
/// silenciosa por parte de quem chama.
pub fn assert_error_code<P: ProtocolPort + ?Sized>(port: &P, url: &str, expected_code: &str) {
    let request = Request::new(url).expect("URL do contrato deve ser válida");
    let error = match port.fetch(&request) {
        Ok(_) => panic!("fetch deveria falhar neste caso do contrato"),
        Err(error) => error,
    };
    assert_eq!(error.code(), expected_code, "código divergente para {url}");
}
