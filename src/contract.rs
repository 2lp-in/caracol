//! Suíte de contrato da porta de protocolo.
//!
//! Funções de asserção genéricas sobre qualquer `ProtocolPort`.
//! O fake as passa agora (testes em `tests/contract_fake.rs`); os
//! adaptadores reais (#5 Gemini, #9 IPFS) rodam **esta mesma suíte**
//! contra si antes de serem aceitos.

use crate::core::Request;
use crate::error::CaracolError;
use crate::ipfs::{BackendContent, IpfsBackend};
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

/// O adaptador pede input (status 10/11 do Gemini) com o erro
/// nomeado `ERR_INPUT_REQUIRED`, marcando a sensibilidade que a
/// spec §6 manda — responder é da política de input do núcleo
/// (ticket #6), nunca do adaptador.
pub fn assert_input_required<P: ProtocolPort + ?Sized>(port: &P, url: &str, sensitive: bool) {
    let request = Request::new(url).expect("URL do contrato deve ser válida");
    match port.fetch(&request) {
        Ok(_) => panic!("fetch deveria pedir input neste caso do contrato"),
        Err(CaracolError::InputRequired {
            sensitive: found, ..
        }) => {
            assert_eq!(found, sensitive, "sensibilidade divergente para {url}");
        }
        Err(error) => {
            panic!(
                "esperava ERR_INPUT_REQUIRED para {url}, veio {}",
                error.code()
            )
        }
    }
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

// ---------------------------------------------------------------------
// Suíte de contrato da porta de backend IPFS (ADR-0003): as
// mesmas asserções provam qualquer `IpfsBackend` — o fake em
// memória, o `embed` (ticket #9) e o `daemon` (ticket #10).
// ---------------------------------------------------------------------

fn backend_path(path: &[&str]) -> Vec<String> {
    path.iter().map(|s| s.to_string()).collect()
}

/// O arquivo volta íntegro pelo backend, qualquer que seja o
/// fatiamento do fluxo.
pub fn assert_backend_file<B: IpfsBackend + ?Sized>(
    backend: &B,
    root: &str,
    path: &[&str],
    expected: &[u8],
) {
    match backend
        .fetch(root, &backend_path(path))
        .expect("fetch do contrato deve funcionar")
    {
        BackendContent::File { mut body, .. } => {
            let bytes = body.collect().expect("coleta do corpo não deve falhar");
            assert_eq!(bytes, expected, "corpo divergente para {root}/{path:?}");
        }
        BackendContent::Directory { .. } => {
            panic!("esperava arquivo em {root}/{path:?}, veio diretório")
        }
    }
}

/// O diretório lista exatamente as entradas esperadas (nomes,
/// sem ordem imposta).
pub fn assert_backend_directory<B: IpfsBackend + ?Sized>(
    backend: &B,
    root: &str,
    path: &[&str],
    expected_names: &[&str],
) {
    match backend
        .fetch(root, &backend_path(path))
        .expect("fetch do contrato deve funcionar")
    {
        BackendContent::Directory { entries, .. } => {
            let mut names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
            names.sort_unstable();
            let mut expected: Vec<&str> = expected_names.to_vec();
            expected.sort_unstable();
            assert_eq!(names, expected, "entradas divergentes para {root}/{path:?}");
        }
        BackendContent::File { .. } => {
            panic!("esperava diretório em {root}/{path:?}, veio arquivo")
        }
    }
}

/// O nome IPNS/DNSLink resolve pro CID esperado.
pub fn assert_backend_resolves_name<B: IpfsBackend + ?Sized>(
    backend: &B,
    name: &str,
    expected_cid: &str,
) {
    let resolved = backend
        .resolve_name(name)
        .expect("resolução do contrato deve funcionar");
    assert_eq!(resolved, expected_cid, "CID divergente para o nome {name}");
}

/// O erro do backend chega com o código nomeado esperado.
pub fn assert_backend_error_code<B: IpfsBackend + ?Sized>(
    backend: &B,
    root: &str,
    path: &[&str],
    expected_code: &str,
) {
    let error = match backend.fetch(root, &backend_path(path)) {
        Ok(_) => panic!("fetch deveria falhar neste caso do contrato"),
        Err(error) => error,
    };
    assert_eq!(
        error.code(),
        expected_code,
        "código divergente para {root}/{path:?}"
    );
}
