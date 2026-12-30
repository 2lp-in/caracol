//! Contrato do IPFS (ticket #9) sobre o backend fake em memória:
//! a suíte da porta de backend (ADR-0003) e a superfície `fetch`
//! do adaptador (adendo do ticket: status/headers/corpo no
//! formato das `*-fetch`). A mesma suíte roda contra o `embed`
//! em `tests/ipfs_embed.rs`. Desenho: `docs/dev/ipfs.md`.

use caracol::contract::{
    assert_backend_directory, assert_backend_error_code, assert_backend_file,
    assert_backend_resolves_name, assert_body_intact, assert_error_code, assert_status_and_header,
};
use caracol::core::Request;
use caracol::fake::FakeIpfsBackend;
use caracol::ipfs::{BackendContent, DirEntry, IpfsBackend, IpfsPort};
use caracol::port::ProtocolPort;
use caracol::registry::Registry;

/// CIDv1 do arquivo conhecido do spike do #8 (raiz dos arquivos).
const ROOT: &str = "bafkreie536ev3gfgiezo3txe3un3ckktogc6yhs2yghs7sk2c2drxvpv6y";
/// CIDv0 usado como raiz da árvore de diretórios do fake.
const TREE: &str = "QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG";

fn fake_backend() -> FakeIpfsBackend {
    let mut backend = FakeIpfsBackend::new().with_chunk_size(3);
    backend.add_file(ROOT, &["hello.txt"], b"conteudo conhecido\n");
    backend.add_file(TREE, &["docs", "intro.md"], b"# intro\n");
    backend.add_dir(
        TREE,
        &[],
        vec![
            DirEntry {
                name: "docs".to_string(),
                cid: "CID-DOCS".to_string(),
                is_dir: true,
                size: None,
            },
            DirEntry {
                name: "hello.txt".to_string(),
                cid: ROOT.to_string(),
                is_dir: false,
                size: Some(19),
            },
        ],
    );
    backend.add_name("example.com", TREE);
    backend
}

#[test]
fn contrato_backend_arquivo() {
    let backend = fake_backend();
    assert_backend_file(&backend, ROOT, &["hello.txt"], b"conteudo conhecido\n");
}

#[test]
fn contrato_backend_diretorio() {
    let backend = fake_backend();
    assert_backend_directory(&backend, TREE, &[], &["docs", "hello.txt"]);
}

#[test]
fn contrato_backend_resolve_nome() {
    let backend = fake_backend();
    assert_backend_resolves_name(&backend, "example.com", TREE);
}

#[test]
fn contrato_backend_nao_encontrado() {
    let backend = fake_backend();
    assert_backend_error_code(&backend, ROOT, &["falta.txt"], "ERR_NOT_FOUND");
    let error = backend
        .resolve_name("ninguem.example")
        .expect_err("nome sem destino deve falhar");
    assert_eq!(error.code(), "ERR_NOT_FOUND");
}

#[test]
fn superficie_fetch_arquivo() {
    let port = IpfsPort::new(fake_backend());
    let url = format!("ipfs://{ROOT}/hello.txt");
    assert_status_and_header(&port, &url, 200, "content-type", "text/plain");
    assert_status_and_header(&port, &url, 200, "content-length", "19");
    assert_body_intact(&port, &url, b"conteudo conhecido\n");
}

#[test]
fn superficie_fetch_diretorio_redirect_e_listagem() {
    let port = IpfsPort::new(fake_backend());
    // Sem a barra final: redirect pro endereço com a barra.
    let request = Request::new(&format!("ipfs://{TREE}")).expect("URL válida");
    let response = port.fetch(&request).expect("redirect do diretório");
    assert_eq!(response.status, 301);
    assert_eq!(
        response.header("location"),
        Some(format!("ipfs://{TREE}/").as_str())
    );
    // Com a barra: a listagem em HTML.
    let url = format!("ipfs://{TREE}/");
    assert_status_and_header(&port, &url, 200, "content-type", "text/html; charset=utf-8");
    let request = Request::new(&url).expect("URL válida");
    let mut response = port.fetch(&request).expect("listagem");
    let body = response.body.collect().expect("corpo da listagem");
    let html = String::from_utf8(body).expect("listagem é UTF-8");
    assert!(
        html.contains("<a href=\"docs/\""),
        "listagem sem docs: {html}"
    );
    assert!(
        html.contains("<a href=\"hello.txt\""),
        "listagem sem hello.txt: {html}"
    );
}

#[test]
fn superficie_fetch_ipns() {
    let port = IpfsPort::new(fake_backend());
    assert_body_intact(&port, "ipns://example.com/docs/intro.md", b"# intro\n");
    assert_error_code(&port, "ipns://ninguem.example/x", "ERR_NOT_FOUND");
}

#[test]
fn superficie_fetch_erros_nomeados() {
    let port = IpfsPort::new(fake_backend());
    assert_error_code(&port, "ipfs://nao-e-cid/x", "ERR_INVALID_CID");
    assert_error_code(&port, &format!("ipfs://{ROOT}/falta.txt"), "ERR_NOT_FOUND");
    let request = Request::new(&format!("ipfs://{ROOT}/hello.txt"))
        .expect("URL válida")
        .with_method(caracol::core::Method::Post);
    let error = port.fetch(&request).expect_err("POST deve ser recusado");
    assert_eq!(error.code(), "ERR_UNSUPPORTED_METHOD");
}

// ---------------------------------------------------------------------
// Provas negativas da suíte de contrato (rodada complementar da
// ph7): os helpers de asserção precisam *falhar* quando a
// expectativa está errada — sem estas provas, esvaziar o corpo de
// um helper passaria batido (escapes reais da primeira rodada).
// ---------------------------------------------------------------------

#[test]
#[should_panic(expected = "corpo divergente")]
fn contrato_backend_arquivo_errado_panica() {
    let backend = fake_backend();
    assert_backend_file(&backend, ROOT, &["hello.txt"], b"conteudo errado\n");
}

#[test]
#[should_panic(expected = "entradas divergentes")]
fn contrato_backend_diretorio_errado_panica() {
    let backend = fake_backend();
    assert_backend_directory(&backend, TREE, &[], &["docs"]);
}

#[test]
#[should_panic(expected = "CID divergente")]
fn contrato_backend_nome_errado_panica() {
    let backend = fake_backend();
    assert_backend_resolves_name(&backend, "example.com", ROOT);
}

#[test]
#[should_panic(expected = "código divergente")]
fn contrato_backend_codigo_errado_panica() {
    let backend = fake_backend();
    assert_backend_error_code(&backend, ROOT, &["falta.txt"], "ERR_TIMEOUT");
}

/// O fatiamento programado no fake (`with_chunk_size`) é observável
/// no fluxo: os pedaços chegam com o tamanho pedido, e sem
/// programação o corpo vem num pedaço só (escape real da ph7: o
/// construtor virando `Default::default()` não mudava nenhum
/// corpo *coletado*, só o fatiamento).
#[test]
fn contrato_backend_respeita_o_fatiamento() {
    fn tamanhos_dos_pedacos(backend: &FakeIpfsBackend) -> Vec<usize> {
        let BackendContent::File { mut body, .. } = backend
            .fetch(ROOT, &["hello.txt".to_string()])
            .expect("fetch do arquivo do contrato")
        else {
            panic!("esperava arquivo, veio diretório");
        };
        let mut tamanhos = Vec::new();
        while let Some(chunk) = body.next_chunk() {
            tamanhos.push(chunk.expect("pedaço sem erro").len());
        }
        tamanhos
    }

    // fake_backend programa with_chunk_size(3): 19 bytes em 3+3+3+3+3+3+1.
    assert_eq!(
        tamanhos_dos_pedacos(&fake_backend()),
        vec![3, 3, 3, 3, 3, 3, 1]
    );

    let mut sem_fatia = FakeIpfsBackend::new();
    sem_fatia.add_file(ROOT, &["hello.txt"], b"conteudo conhecido\n");
    assert_eq!(tamanhos_dos_pedacos(&sem_fatia), vec![19]);
}

#[test]
fn registro_despacha_ipfs_e_ipns() {
    let mut registry = Registry::new();
    registry.register("ipfs", Box::new(IpfsPort::new(fake_backend())));
    registry.register("ipns", Box::new(IpfsPort::new(fake_backend())));
    let url = format!("ipfs://{ROOT}/hello.txt");
    assert_body_intact(&registry, &url, b"conteudo conhecido\n");
    assert_body_intact(&registry, "ipns://example.com/docs/intro.md", b"# intro\n");
}
