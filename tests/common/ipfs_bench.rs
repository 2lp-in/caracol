//! Bancada IPFS dos testes do ticket #9: nós `rust-ipfs` locais
//! de verdade, em `127.0.0.1`, com conteúdo conhecido publicado.
//! Hermética: nenhum nó da bancada chama o bootstrap público e
//! nenhum teste disca pra fora — os pares se conectam pelos
//! multiaddrs que a própria bancada devolve.
//!
//! Os nós da bancada vivem em threads destacadas e morrem com o
//! processo de teste (como o servidor Gemini da bancada, que vive
//! enquanto o binário de teste vive); os repos ficam em
//! diretórios temporários próprios.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use futures::StreamExt;
use rust_ipfs::builder::DefaultIpfsBuilder as IpfsBuilder;
use rust_ipfs::{Ipfs, IpfsPath, Multiaddr, Protocol};

/// Conteúdo de `hello.txt`, na raiz da árvore publicada.
pub const HELLO: &[u8] = b"ola, caracol: arquivo da bancada\n";
/// Conteúdo de `sub/inner.txt`, dentro da árvore publicada.
pub const INNER: &[u8] = b"dentro do subdiretorio\n";
/// Conteúdo do arquivo solto (fora da árvore).
pub const SOLO: &[u8] = b"arquivo solto da bancada\n";

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn bench_base(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "caracol-ipfs-bench-{tag}-{}-{n}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("diretório da bancada");
    dir
}

async fn start_node(repo: PathBuf) -> Ipfs {
    let ipfs = IpfsBuilder::new()
        .with_default()
        .enable_tcp()
        .add_listening_addr(
            "/ip4/127.0.0.1/tcp/0"
                .parse::<Multiaddr>()
                .expect("multiaddr da bancada"),
        )
        .set_path(&repo)
        .start()
        .await
        .expect("nó da bancada sobe");
    // Sem isto os nós ficam em modo cliente da DHT (o automático
    // não promove quem só escuta em 127.0.0.1): não entram nas
    // tabelas de rotas nem respondem a consultas — descoberta e
    // IPNS não andam. É o mesmo gesto que o `Node` de testes da
    // própria base faz ao nascer.
    ipfs.dht_mode(rust_ipfs::DhtMode::Server)
        .await
        .expect("nó da bancada vira servidor da DHT");
    ipfs
}

/// Espera o endereço TCP de escuta do nó e devolve
/// `(multiaddr completo com /p2p/, peer_id)`.
async fn wait_addr(ipfs: &Ipfs) -> (String, String) {
    for _ in 0..200 {
        let info = ipfs.identity(None).await.expect("identidade da bancada");
        if let Some(mut addr) = info
            .listen_addrs
            .iter()
            .find(|a| a.iter().any(|p| matches!(p, Protocol::Tcp(_))))
            .cloned()
        {
            let peer_id = info.peer_id.to_string();
            addr.push(Protocol::P2p(info.peer_id));
            return (addr.to_string(), peer_id);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("nó da bancada sem endereço TCP a tempo");
}

/// Adiciona um arquivo avulso e devolve `(CID, tamanho total)`:
/// o último `CompletedStatus` do fluxo é a raiz do arquivo, e o
/// tamanho total é o do bloco raiz (os arquivos da bancada têm
/// um bloco só).
async fn add_file(ipfs: &Ipfs, path: PathBuf) -> (cid::Cid, u64) {
    let mut stream = ipfs.add_unixfs(path);
    let mut root: Option<String> = None;
    while let Some(status) = stream.next().await {
        match status {
            rust_ipfs::unixfs::UnixfsStatus::CompletedStatus { path, .. } => {
                root = Some(path.to_string());
            }
            rust_ipfs::unixfs::UnixfsStatus::FailedStatus { error, .. } => {
                panic!("add da bancada falhou: {error}");
            }
            _ => {}
        }
    }
    let root = root.expect("add da bancada completa");
    let cid_text = root
        .trim_start_matches("/ipfs/")
        .split('/')
        .next()
        .expect("CID raiz do add");
    let cid: cid::Cid = cid_text.parse().expect("CID raiz parseia");
    let block = ipfs
        .repo()
        .get_block_now(&cid)
        .await
        .expect("bloco raiz legível")
        .expect("bloco raiz existe");
    (cid, block.data().len() as u64)
}

/// Monta a árvore escrita por `write_tree` e devolve o CID do
/// diretório raiz: o `add` do nó só aceita arquivo avulso, então
/// os arquivos entram um a um e o diretório é ligado com o
/// construtor de árvores da base (`rust-unixfs`), com os blocos
/// inseridos no repo do nó.
async fn add_tree(ipfs: &Ipfs, tree: &std::path::Path) -> String {
    let (hello_cid, hello_size) = add_file(ipfs, tree.join("hello.txt")).await;
    let (blob_cid, blob_size) = add_file(ipfs, tree.join("blob.bin")).await;
    let (inner_cid, inner_size) = add_file(ipfs, tree.join("sub").join("inner.txt")).await;
    // Sem `wrap_with_directory` o construtor aceita um elemento
    // só na raiz; com ele, a raiz é um diretório novo contendo
    // todas as entradas — a árvore da bancada.
    let mut options = rust_unixfs::dir::builder::TreeOptions::default();
    options.wrap_with_directory();
    let mut builder = rust_unixfs::dir::builder::BufferingTreeBuilder::new(options);
    builder
        .put_link("hello.txt", hello_cid, hello_size)
        .expect("link do hello");
    builder
        .put_link("blob.bin", blob_cid, blob_size)
        .expect("link do blob");
    builder
        .put_link("sub/inner.txt", inner_cid, inner_size)
        .expect("link do inner");
    let mut blocks = Vec::new();
    let mut root_cid: Option<cid::Cid> = None;
    for node in builder.build() {
        let node = node.expect("nó da árvore monta");
        root_cid = Some(node.cid);
        blocks.push(
            rust_ipfs::block::Block::new(node.cid, node.block.into_vec())
                .expect("bloco da árvore válido"),
        );
    }
    ipfs.repo()
        .put_blocks(blocks)
        .await
        .expect("blocos da árvore entram no repo");
    root_cid.expect("árvore tem raiz").to_string()
}

/// Publica o registro IPNS em segundo plano. Publicar exige
/// quorum na DHT (ao menos um par pra receber o registro), e o
/// provedor nasce sozinho — então a primeira tentativa espera
/// um par conectado. A espera importa: uma tentativa sem quorum
/// grava o registro só no datastore local, e a base passa a
/// responder "já publicado" nas seguintes sem nunca repetir o
/// `dht_put` — o registro ficaria invisível pra rede. Com o
/// primeiro `dht_put` feito com par presente, as republicações
/// periódicas da base mantêm o registro vivo.
fn spawn_ipns_publisher(ipfs: Ipfs, root: IpfsPath) {
    tokio::spawn(async move {
        for _ in 0..240 {
            let connected =
                matches!(ipfs.connected().await, Ok(peers) if !peers.is_empty());
            if connected && ipfs.publish_ipns(&root).await.is_ok() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });
}

/// Escreve a árvore conhecida da bancada e devolve o diretório:
/// `hello.txt`, `blob.bin` e `sub/inner.txt`.
fn write_tree(base: &std::path::Path) -> PathBuf {
    let tree = base.join("tree");
    std::fs::create_dir_all(tree.join("sub")).expect("árvore da bancada");
    std::fs::write(tree.join("hello.txt"), HELLO).expect("hello da bancada");
    std::fs::write(tree.join("blob.bin"), (0u8..=255).collect::<Vec<u8>>())
        .expect("blob da bancada");
    std::fs::write(tree.join("sub").join("inner.txt"), INNER).expect("inner da bancada");
    tree
}

/// O que o nó provedor publicou.
#[allow(dead_code)]
pub struct ProviderInfo {
    /// Multiaddr completo (`/ip4/127.0.0.1/tcp/<porta>/p2p/<id>`).
    pub addr: String,
    /// O peer id do provedor — também o nome IPNS publicado.
    pub peer_id: String,
    /// CID da raiz da árvore.
    pub dir_cid: String,
    /// CID do arquivo solto.
    pub file_cid: String,
    /// Nome IPNS (o peer id do provedor) que resolve pra árvore.
    pub ipns_name: String,
}

/// Sobe um nó provedor com a árvore, o arquivo solto e um
/// registro IPNS (pro próprio id) apontando pra árvore.
pub fn start_provider() -> ProviderInfo {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("runtime da bancada");
        runtime.block_on(async move {
            let base = bench_base("provider");
            let ipfs = start_node(base.join("repo")).await;
            let (addr, peer_id) = wait_addr(&ipfs).await;
            let tree = write_tree(&base);
            let dir_cid = add_tree(&ipfs, &tree).await;
            let solo = base.join("solo.txt");
            std::fs::write(&solo, SOLO).expect("solo da bancada");
            let (file_cid, _) = add_file(&ipfs, solo).await;
            let file_cid = file_cid.to_string();
            let root: IpfsPath = format!("/ipfs/{dir_cid}")
                .parse()
                .expect("caminho da árvore");
            spawn_ipns_publisher(ipfs.clone(), root);
            let info = ProviderInfo {
                addr,
                ipns_name: peer_id.clone(),
                peer_id,
                dir_cid,
                file_cid,
            };
            tx.send(info).expect("info da bancada");
            futures::future::pending::<()>().await;
        });
    });
    rx.recv_timeout(Duration::from_secs(180))
        .expect("provedor da bancada sobe a tempo")
}

/// A rede mínima pra prova de descoberta via DHT: um nó-ponte e
/// um provedor que só conhece a ponte. O cliente (o backend sob
/// teste) recebe **só** o endereço da ponte: achar o conteúdo é
/// trabalho da DHT.
#[allow(dead_code)]
pub struct NetInfo {
    /// Multiaddr do nó-ponte — o único endereço dado ao cliente.
    pub bridge_addr: String,
    /// CID da raiz da árvore do provedor.
    pub dir_cid: String,
    /// CID do arquivo solto do provedor.
    pub file_cid: String,
    /// Nome IPNS do provedor (o peer id dele).
    pub ipns_name: String,
}

/// Sobe a rede da prova de DHT: ponte + provedor anunciando os
/// CIDs e o registro IPNS na DHT local.
pub fn start_net() -> NetInfo {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().expect("runtime da bancada");
        runtime.block_on(async move {
            let bridge_base = bench_base("bridge");
            let bridge = start_node(bridge_base.join("repo")).await;
            let (bridge_addr, _) = wait_addr(&bridge).await;

            let base = bench_base("net-provider");
            let ipfs = start_node(base.join("repo")).await;
            let (_, peer_id) = wait_addr(&ipfs).await;
            ipfs.connect(bridge_addr.parse::<Multiaddr>().expect("addr da ponte"))
                .await
                .expect("provedor conecta na ponte");

            let tree = write_tree(&base);
            let dir_cid = add_tree(&ipfs, &tree).await;
            let solo = base.join("solo.txt");
            std::fs::write(&solo, SOLO).expect("solo da bancada");
            let (file_cid, _) = add_file(&ipfs, solo).await;
            let file_cid = file_cid.to_string();
            for cid_text in [&dir_cid, &file_cid] {
                let path: IpfsPath = format!("/ipfs/{cid_text}")
                    .parse()
                    .expect("caminho da bancada");
                let cid = *path.root().cid().expect("CID do caminho");
                ipfs.provide(cid).await.expect("anúncio na DHT local");
            }
            let root: IpfsPath = format!("/ipfs/{dir_cid}")
                .parse()
                .expect("caminho da árvore");
            spawn_ipns_publisher(ipfs.clone(), root);

            let info = NetInfo {
                bridge_addr,
                dir_cid,
                file_cid,
                ipns_name: peer_id,
            };
            tx.send(info).expect("info da rede da bancada");
            futures::future::pending::<()>().await;
        });
    });
    rx.recv_timeout(Duration::from_secs(180))
        .expect("rede da bancada sobe a tempo")
}
