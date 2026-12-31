//! O backend `embed` contra a bancada IPFS local (ticket #9):
//! arquivo, diretório com caminho, listagem, IPNS e descoberta
//! via DHT local, não-encontrado, timeout e a limpeza do
//! efêmero. Tudo hermético — os nós só falam entre si, em
//! `127.0.0.1`. Desenho: `docs/dev/ipfs.md`.

#[path = "common/ipfs_bench.rs"]
mod ipfs_bench;

use std::time::{Duration, Instant};

use caracol::cli::{self, Options};
use caracol::contract::{assert_backend_directory, assert_backend_error_code, assert_backend_file};
use caracol::core::Request;
use caracol::ipfs::{EmbedBackend, IpfsBackend, IpfsPort};
use caracol::port::ProtocolPort;
use caracol::registry::Registry;
use ipfs_bench::{HELLO, INNER, SOLO};

/// Prazo folgado pros nós locais sob carga da esteira.
const LOCAL_TIMEOUT: Duration = Duration::from_secs(60);

fn hermetic(addr: &str) -> EmbedBackend {
    EmbedBackend::hermetic(vec![addr.to_string()], LOCAL_TIMEOUT)
}

/// Tenta `op` até dar certo ou estourar o prazo total: a DHT
/// local e o IPNS aquecem de forma assíncrona, e a prova é do
/// desfecho, não da primeira tentativa.
fn until<T>(total: Duration, mut op: impl FnMut() -> Result<T, caracol::error::CaracolError>) -> T {
    let start = Instant::now();
    loop {
        match op() {
            Ok(value) => return value,
            Err(error) => {
                assert!(
                    start.elapsed() <= total,
                    "operação não convergiu em {total:?}: último erro {error}"
                );
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
}

#[test]
fn embed_arquivo_solto() {
    let info = ipfs_bench::start_provider();
    let backend = hermetic(&info.addr);
    assert_backend_file(&backend, &info.file_cid, &[], SOLO);
}

#[test]
fn embed_arquivo_em_diretorio_com_caminho() {
    let info = ipfs_bench::start_provider();
    let backend = hermetic(&info.addr);
    assert_backend_file(&backend, &info.dir_cid, &["hello.txt"], HELLO);
    assert_backend_file(&backend, &info.dir_cid, &["sub", "inner.txt"], INNER);
    let blob = backend
        .fetch(&info.dir_cid, &["blob.bin".to_string()])
        .expect("blob da bancada");
    let caracol::ipfs::BackendContent::File { size, mut body } = blob else {
        panic!("blob deveria ser arquivo");
    };
    assert_eq!(size, Some(256));
    assert_eq!(body.collect().expect("corpo do blob").len(), 256);
}

#[test]
fn embed_diretorio_lista_entradas() {
    let info = ipfs_bench::start_provider();
    let backend = hermetic(&info.addr);
    assert_backend_directory(
        &backend,
        &info.dir_cid,
        &[],
        &["blob.bin", "hello.txt", "sub"],
    );
}

#[test]
fn embed_superficie_fetch_completa() {
    let info = ipfs_bench::start_provider();
    let port = IpfsPort::new(hermetic(&info.addr));

    let request = Request::new(&format!("ipfs://{}/hello.txt", info.dir_cid)).expect("URL válida");
    let mut response = port.fetch(&request).expect("arquivo pelo adaptador");
    assert_eq!(response.status, 200);
    assert_eq!(response.header("content-type"), Some("text/plain"));
    assert_eq!(response.body.collect().expect("corpo"), HELLO);

    let request = Request::new(&format!("ipfs://{}", info.dir_cid)).expect("URL válida");
    let response = port.fetch(&request).expect("redirect do diretório");
    assert_eq!(response.status, 301);

    let request = Request::new(&format!("ipfs://{}/", info.dir_cid)).expect("URL válida");
    let mut response = port.fetch(&request).expect("listagem pelo adaptador");
    assert_eq!(response.status, 200);
    let html = String::from_utf8(response.body.collect().expect("corpo da listagem"))
        .expect("listagem é UTF-8");
    assert!(html.contains("hello.txt"), "listagem sem hello.txt: {html}");
    assert!(html.contains("sub/"), "listagem sem sub/: {html}");
}

#[test]
fn embed_ipns_resolve_e_busca() {
    let info = ipfs_bench::start_provider();
    let backend = hermetic(&info.addr);
    until(Duration::from_secs(90), || {
        match backend.resolve_name(&info.ipns_name) {
            Ok(cid) if cid == info.dir_cid => Ok(()),
            Ok(cid) => Err(caracol::error::CaracolError::Protocol {
                message: format!("resolveu pra {cid}, esperava {}", info.dir_cid),
            }),
            Err(error) => Err(error),
        }
    });
    let resolved = backend
        .resolve_name(&info.ipns_name)
        .expect("nome resolve depois de aquecer");
    assert_backend_file(&backend, &resolved, &["hello.txt"], HELLO);
}

#[test]
fn embed_descoberta_via_dht_local() {
    let net = ipfs_bench::start_net();
    // O cliente só conhece a ponte: quem acha o provedor é a DHT.
    let backend = hermetic(&net.bridge_addr);
    until(Duration::from_secs(120), || {
        backend
            .fetch(&net.file_cid, &[])
            .and_then(|content| match content {
                caracol::ipfs::BackendContent::File { mut body, .. } => {
                    let bytes = body.collect()?;
                    assert_eq!(bytes, SOLO);
                    Ok(())
                }
                _ => Err(caracol::error::CaracolError::Protocol {
                    message: "esperava arquivo".to_string(),
                }),
            })
    });
}

#[test]
fn embed_nao_encontrado_em_diretorio_existente() {
    let info = ipfs_bench::start_provider();
    let backend = hermetic(&info.addr);
    assert_backend_error_code(
        &backend,
        &info.dir_cid,
        &["nao-existe.txt"],
        "ERR_NOT_FOUND",
    );
}

#[test]
fn embed_timeout_sem_pares() {
    // Nó sem nenhum par e sem bootstrap: o conteúdo não tem de
    // onde vir, e o desfecho nomeado é o prazo — não um hang.
    let backend = EmbedBackend::hermetic(Vec::new(), Duration::from_secs(3));
    let start = Instant::now();
    let error = backend
        .fetch(
            "bafkreie536ev3gfgiezo3txe3un3ckktogc6yhs2yghs7sk2c2drxvpv6y",
            &[],
        )
        .expect_err("sem pares, a busca estoura o prazo");
    assert_eq!(error.code(), "ERR_TIMEOUT");
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "o prazo do backend segura a operação: {:?}",
        start.elapsed()
    );
}

#[test]
fn embed_resolve_timeout_curto_sem_pares() {
    // Prazo curto de propósito, menor que a folga de 10s da espera
    // em `resolve_name`: a folga é uma soma sobre o prazo. Sem
    // pares, a consulta à DHT volta vazia e o nome não publicado
    // dá ERR_NOT_FOUND — pelo caminho normal, sem a espera virar
    // o desfecho. (Prova da mutação complementar do #9: com a
    // folga trocada por subtração, a bancada de 60s não via
    // diferença — a espera mutante ainda era maior que o trabalho;
    // com prazo de 3s, a subtração nem sequer se sustenta.)
    let backend = EmbedBackend::hermetic(Vec::new(), Duration::from_secs(3));
    let start = Instant::now();
    let error = backend
        .resolve_name("QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG")
        .expect_err("sem pares, o nome não publicado não resolve");
    assert_eq!(error.code(), "ERR_NOT_FOUND");
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "o prazo do backend segura a resolução: {:?}",
        start.elapsed()
    );
}

#[test]
fn embed_limpa_o_repo_temporario() {
    let info = ipfs_bench::start_provider();
    let root =
        std::env::temp_dir().join(format!("caracol-ipfs-test-{}-limpeza", std::process::id()));
    let backend = hermetic(&info.addr).with_temp_root(root.clone());
    assert_backend_file(&backend, &info.file_cid, &[], SOLO);
    // O diretório de trabalho da operação some com ela; o que
    // pode restar é, no máximo, a raiz dada (vazia).
    until(Duration::from_secs(15), || {
        let leftovers = std::fs::read_dir(&root)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false);
        if leftovers {
            Err(caracol::error::CaracolError::Protocol {
                message: "repo temporário ainda presente".to_string(),
            })
        } else {
            Ok(())
        }
    });
    // E o backend segue utilizável depois da limpeza.
    assert_backend_file(&backend, &info.file_cid, &[], SOLO);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn cli_executa_ipfs_pelo_registro() {
    let info = ipfs_bench::start_provider();
    let mut registry = Registry::new();
    registry.register("ipfs", Box::new(IpfsPort::new(hermetic(&info.addr))));
    let options = Options {
        url: format!("ipfs://{}/hello.txt", info.dir_cid),
        include: true,
        ..Options::default()
    };
    let mut out: Vec<u8> = Vec::new();
    let mut diag: Vec<u8> = Vec::new();
    let code = cli::execute(&options, &registry, &mut out, &mut diag);
    assert_eq!(code, 0, "diag: {}", String::from_utf8_lossy(&diag));
    let text = String::from_utf8(out).expect("saída da CLI é UTF-8");
    assert!(text.starts_with("200\n"), "saída sem a cabeça: {text}");
    assert!(text.contains("Content-Type: text/plain"), "cabeça: {text}");
    assert!(text.ends_with(std::str::from_utf8(HELLO).expect("HELLO é UTF-8")));
}
