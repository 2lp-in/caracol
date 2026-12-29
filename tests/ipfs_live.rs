//! Provas vivas do IPFS (ticket #9), nomeadas pelo spike do #8:
//! descoberta via DHT pública e IPNS/DNSLink ao vivo. São
//! `#[ignore]` porque dependem da rede pública — rodam sob
//! demanda (`cargo test --test ipfs_live -- --ignored`) e o
//! desfecho (sucesso ou a evidência do limite do ambiente) vai
//! pro laudo do ticket. A suíte normal prova as equivalentes
//! herméticas em `tests/ipfs_embed.rs`.

use std::time::Duration;

use caracol::core::Request;
use caracol::ipfs::{EmbedBackend, IpfsPort};
use caracol::port::ProtocolPort;

fn live_port() -> IpfsPort<EmbedBackend> {
    IpfsPort::new(EmbedBackend::default().with_timeout(Duration::from_secs(90)))
}

#[test]
#[ignore = "prova viva: exige a rede pública IPFS (DHT)"]
fn viva_dht_publica_busca_conteudo_conhecido() {
    // Arquivo de exemplo público e amplamente replicado (o
    // "hello world" dos docs do IPFS).
    let port = live_port();
    let request =
        Request::new("ipfs://Qmf412jQZiuVUtdgnB36FXFX7xg5V6KEbSJ4dpQuhkLyfD").expect("URL válida");
    let mut response = port
        .fetch(&request)
        .expect("a DHT pública devolve o conteúdo");
    assert_eq!(response.status, 200);
    let body = response.body.collect().expect("corpo do conteúdo vivo");
    assert!(!body.is_empty(), "corpo vivo não pode ser vazio");
}

#[test]
#[ignore = "prova viva: exige DNS público e a rede IPFS"]
fn viva_ipns_dnslink_ipfs_io() {
    // `_dnslink.ipfs.io` aponta pro site do projeto; a resolução
    // atravessa DNSLink → IPNS → o conteúdo, tudo ao vivo.
    let port = live_port();
    let request = Request::new("ipns://ipfs.io/").expect("URL válida");
    let mut response = port.fetch(&request).expect("o DNSLink resolve ao vivo");
    assert_eq!(response.status, 200);
    let body = response.body.collect().expect("corpo do site vivo");
    assert!(!body.is_empty(), "corpo vivo não pode ser vazio");
}
