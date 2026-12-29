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
    IpfsBuilder::new()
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
        .expect("nó da bancada sobe")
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

/// Publica um arquivo ou árvore e devolve o CID raiz (sem o
/// prefixo `/ipfs/`): o último `CompletedStatus` do fluxo é a
/// raiz do que foi adicionado.
async fn add_path(ipfs: &Ipfs, path: PathBuf) -> String {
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
    root.trim_start_matches("/ipfs/")
        .split('/')
        .next()
        .expect("CID raiz do add")
        .to_string()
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
            let dir_cid = add_path(&ipfs, tree).await;
            let solo = base.join("solo.txt");
            std::fs::write(&solo, SOLO).expect("solo da bancada");
            let file_cid = add_path(&ipfs, solo).await;
            let root: IpfsPath = format!("/ipfs/{dir_cid}")
                .parse()
                .expect("caminho da árvore");
            ipfs.publish_ipns(&root)
                .await
                .expect("IPNS da bancada publica");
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
            let dir_cid = add_path(&ipfs, tree).await;
            let solo = base.join("solo.txt");
            std::fs::write(&solo, SOLO).expect("solo da bancada");
            let file_cid = add_path(&ipfs, solo).await;
            for cid_text in [&dir_cid, &file_cid] {
                let path: IpfsPath = format!("/ipfs/{cid_text}")
                    .parse()
                    .expect("caminho da bancada");
                let cid = *path.cid().expect("CID do caminho");
                ipfs.provide(cid).await.expect("anúncio na DHT local");
            }
            let root: IpfsPath = format!("/ipfs/{dir_cid}")
                .parse()
                .expect("caminho da árvore");
            ipfs.publish_ipns(&root)
                .await
                .expect("IPNS da bancada publica");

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
