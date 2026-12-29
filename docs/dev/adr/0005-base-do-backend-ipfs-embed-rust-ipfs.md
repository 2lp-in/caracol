# ADR-0005 — Base do backend IPFS `embed`: `rust-ipfs` (fork do dariusc93)

Veredito do spike do ticket #8 (2026-12-28), sobre o ADR-0003.

**Contexto.** O ADR-0003 decidiu a porta de backend IPFS com o
`embed` efêmero como padrão, mas deixou a base Rust em aberto.
A pergunta do spike: sobre qual base o backend `embed` do #9 se
constrói, dado o princípio efêmero (nasce, baixa e morre como o
curl; partida a frio conta; sem daemon residente; sem pin na V1)
e a superfície da spec §7 (`ipfs://<cid>[/caminho]` com UnixFS,
arquivos e diretórios; `ipns://` e DNSLink).

## Evidência do levantamento

### `rust-ipfs` — o nome esconde dois projetos

- **`rs-ipfs/rust-ipfs`** (o original): crate `ipfs` parou em
  0.2.1; o roadmap público segue com `/name` em "ainda
  requerido" e o status declarado é alpha. Sem releases
  recentes — não é base viva.
- **`dariusc93/rust-ipfs`** (fork mantido): crate `rust-ipfs`
  **0.16.0** publicada em 2026-07-04 (77 releases no total),
  mantenedor único ativo (dariusc93). A documentação oficial do
  IPFS o lista como implementação Rust interoperável com o
  Kubo: bitswap, DHT Amino (Kademlia), UnixFS, IPNS, CAR e
  pubsub. Licença MIT OR Apache-2.0. Status declarado: alpha,
  "tudo pode mudar" — risco registrado abaixo.
- Cobertura da superfície §7, conferida na API pública da
  0.16.0: `cat_unixfs`/`add_unixfs` sobre o `rust-unixfs`
  0.6.0 (2026-06; walk/resolve de árvores UnixFS, arquivos e
  diretórios); `resolve_ipns` com resolução via **DHT e
  DNSLink**; bitswap próprio sobre `libp2p` 0.56; builder com
  repo em caminho configurável (`set_path`) — dá pra apontar o
  repo pra um diretório temporário por invocação e descartar,
  que é o formato efêmero do Caracol.

### Protótipo descartável (prova, não produto)

Protótipo fora do repo (não mergeado; fonte e medidas
registradas neste ADR): dois nós `rust-ipfs` 0.16.0 em processo,
numa crate binária mínima. O nó A publica um arquivo conhecido
(35 bytes); o nó B, **fresco** (repo temporário vazio), conecta
no A por multiaddr e faz `cat_unixfs` do CID, conferindo os
bytes. CID estável nas três rodadas:
`/ipfs/bafkreie536ev3gfgiezo3txe3un3ckktogc6yhs2yghs7sk2c2drxvpv6y`.

| Medida (3 rodadas) | Valores |
| --- | --- |
| Partida do nó efêmero (builder → pronto) | 9–86 ms |
| Conexão ao par local conhecido | 100–122 ms |
| `cat` até o primeiro byte | 180–285 ms |
| Processo → primeiro byte (caminho completo) | 569–705 ms |

Custos medidos na mesma bancada (VM com CPU compartilhada —
ordem de grandeza, não benchmark): árvore de **473 pacotes** no
`Cargo.lock` do protótipo; binário debug sem strip de **89 MB**;
build frio da árvore na casa das dezenas de minutos nesta VM.
O custo de build/tamanho é real e entra nas consequências; o
custo de partida, que é o que o modelo efêmero sente a cada
invocação, ficou **abaixo de 0,1 s**.

Ressalva de método: a prova é contra par local controlado e
conectado diretamente — não mede descoberta via DHT pública
nem IPNS ao vivo, que são os caminhos lentos conhecidos e já
aceitos como preço da V1 na spec §7.

## Decisão

O backend `embed` do #9 se constrói sobre o **`rust-ipfs`
0.16.x do fork dariusc93**, atrás da porta de backend do
ADR-0003 — a base é detalhe do adaptador, não vaza pra porta
nem pro núcleo. O #9 fixa a versão exata no manifesto e roda a
suíte de contrato contra ela; divergência futura da base se
troca atrás da porta.

## Alternativas recusadas

- **Montar sobre `rust-libp2p` puro.** O `rust-libp2p` é a base
  saudável (0.57.x, MIT, mantido pela organização libp2p, com
  `kad`, identify, transports) — mas ele **não é IPFS**: não
  traz bitswap, UnixFS nem IPNS. Montar a superfície §7 sobre
  ele significa reimplementar e manter bitswap (o
  `libp2p-bitswap-next` externo parou em 0.26.4, 2024-05,
  preso a gerações antigas do libp2p), a resolução IPNS/DHT e
  DNSLink, e colar tudo no UnixFS — ou seja, virar mantenedor
  de uma implementação IPFS própria. É o trabalho que o
  `rust-ipfs` já faz; recusado pelo custo de integração e de
  manutenção, não pela qualidade do libp2p (que entra
  transitivamente como base do escolhido).
- **`ipfs-embed`.** Desenhado pra embutir, mas **sem UnixFS e
  sem IPNS** (a troca com o Kubo é só via modo compat opt-in) e
  **sem manutenção desde 2023** (última release 0.26.1,
  2023-07), sobre libp2p 0.50. Não cobre a spec §7.
- **Iroh (n0).** Abandonou a compatibilidade com o IPFS: sem
  bitswap nem UnixFS, swarm distinto do mainnet (hashes
  BLAKE3 próprios). É outro protocolo, não uma base IPFS.
- **`rs-ipfs` original.** Parado (ver acima); o fork é a
  continuação viva do mesmo código.

## Consequências e riscos (pro #9)

- **Mantenedor único + alpha**: a API da base pode quebrar
  entre minors. Mitigação: versão fixada, suíte de contrato da
  porta como rede de segurança e a troca de base confinada ao
  adaptador.
- **Tamanho e build**: a árvore de dependências é grande
  (473 pacotes no protótipo) e o binário cresce muito em debug;
  o #9 deve medir o binário release (strip+LTO, perfil que o
  repo já usa) e registrar o número no laudo.
- **Repo efêmero**: usar `set_path` pra diretório temporário
  por invocação; nada de repo persistente padrão — persistir
  vira decisão posterior, medida em uso real (spec §7).
- **Pendências de prova do #9** (não deste spike): diretório
  UnixFS com caminho, IPNS via DHT e DNSLink ao vivo, e a
  mesma suíte de contrato contra o backend `daemon` (#10).
