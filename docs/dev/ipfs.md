# Caracol — IPFS: porta de backend e backend `embed` efêmero (desenho)

Desenho do ticket #9: a porta de backend IPFS e o backend
`embed`, que a spec deixou normativos na §7 e o **ADR-0003**
decidiu (porta com dois backends; `embed` efêmero padrão;
`daemon` opcional, desligado por padrão — o `daemon` é o ticket
#10, fora daqui). A base do `embed` é a do **ADR-0005**:
`rust-ipfs` 0.16.x do fork `dariusc93/rust-ipfs`, com a versão
exata fixada no manifesto. O **adendo de desenho aprovado pela
Lumen em 2026-12-29** (comentário 31696 do ticket #9) é parte
deste desenho: API em formato `fetch`, transporte modular em
processo, fronteiras prontas pra WASM e a prova da superfície
`fetch` no aceite.

## Camadas

- `src/ipfs.rs` — **novo**: tudo do IPFS mora aqui.
  - A **parte pura** (sem I/O): interpretação da URL
    (`IpfsTarget`), a tabela de MIME por extensão, o renderizador
    da listagem de diretório e a classificação de nomes IPNS.
    É a parte que um dia compila pra WASM sem cirurgia.
  - A **porta de backend** (`IpfsBackend`): o contrato do
    ADR-0003 em tipos do núcleo — CID e caminhos como texto,
    corpo como `BodyStream`. **Nenhum tipo do `rust-ipfs` cruza
    esta porta** nem aparece na API pública (adendo).
  - O **adaptador de protocolo** (`IpfsPort<B: IpfsBackend>`):
    implementa `ProtocolPort` pros esquemas `ipfs` e `ipns`,
    traduzindo pedido/resposta no formato `fetch` (adendo).
  - O **backend `embed`** (`EmbedBackend`): o único lugar do
    crate que nomeia tipos do `rust-ipfs`. Nó em processo por
    operação, repo em diretório temporário, corpo em fluxo por
    canal, timeout nomeado e limpeza provada.
- `src/fake.rs` — ganha o `FakeIpfsBackend`: backend em memória
  (mapas CID/caminho → conteúdo e nome → CID), pra suíte de
  contrato da porta rodar sem rede, no padrão da casa (fake em
  memória, mesma suíte pros dois lados).
- `src/error.rs` — três variantes novas, com códigos e saídas
  próprias (abaixo).
- `src/cli.rs` — os braços novos de `exit_code_for` e a tabela
  de códigos do `--help`.
- `src/main.rs` — registra o `IpfsPort` com o backend `embed`
  de produção pros esquemas `ipfs` e `ipns` (hoje eles respondem
  `ERR_NO_ADAPTER`).
- `Cargo.toml` — dependências novas, todas já provadas na
  árvore do spike do #8: `rust-ipfs = "=0.16.0"` (versão exata,
  ADR-0005), `tokio` (runtime do nó), `futures` (os fluxos da
  base) e `cid` (o parser puro de CID, abaixo).

## A porta de backend

```rust
pub enum BackendContent {
    File { size: Option<u64>, body: BodyStream },
    Directory { cid: String, entries: Vec<DirEntry> },
}

pub struct DirEntry {
    pub name: String,
    pub cid: String,
    pub is_dir: bool,
    pub size: Option<u64>,
}

pub trait IpfsBackend {
    /// Conteúdo de `/ipfs/<root>/<path...>`: arquivo em fluxo
    /// ou listagem crua de diretório.
    fn fetch(&self, root: &str, path: &[String]) -> Result<BackendContent, CaracolError>;
    /// Resolve um nome IPNS (id ou domínio DNSLink) pro CID raiz.
    fn resolve_name(&self, name: &str) -> Result<String, CaracolError>;
}
```

A porta fala a língua do núcleo: texto, pedaços de bytes e o
erro nomeado. Quem implementa decide como — o `embed` com um nó
`rust-ipfs`, o `daemon` do #10 com a API HTTP do Kubo, o fake
com mapas. A mesma suíte de contrato (`src/contract.rs`, seção
da porta de backend) prova qualquer implementação.

## O adaptador (`IpfsPort`) — superfície `fetch`

`fetch(request)`:

1. **Método**: diferente de `GET` (ou corpo presente) →
   `ERR_UNSUPPORTED_METHOD`, como no Gemini (a CLI já recusa
   antes; a porta se defende sozinha).
2. **Interpretação da URL** (pura): o `rest` da URL é
   `<raiz>/<segmentos...>`:
   - `ipfs`: a raiz é um CID, validado **antes** de qualquer
     nó nascer, pelo parser puro da crate `cid` (multiformats —
     não é tipo do `rust-ipfs`; o valor validado segue como
     texto). CID inválido → `ERR_INVALID_CID` (novo).
   - `ipns`: a raiz é um nome — id IPNS (quando parseia como
     CID) ou domínio DNSLink (o resto). Nome vazio →
     `ERR_INVALID_URL`. A resolução é do backend
     (`resolve_name`), que devolve o CID raiz; o restante do
     caminho segue como no `ipfs`.
   - Segmentos passam por percent-decoding puro (`%XX`;
     sequência inválida fica literal, documentado aqui pra não
     virar surpresa). Segmentos vazios no meio colapsam; a
     barra final é lembrada (decide a listagem, abaixo).
3. **Arquivo** → status **200**, `Content-Type` pelo MIME da
   extensão do último segmento (tabela abaixo; sem segmento ou
   sem extensão conhecida → `application/octet-stream`),
   `Content-Length` quando o backend conhece o tamanho, corpo
   em fluxo.
4. **Diretório**:
   - URL **sem** barra final → status **301** com `Location`
     pra mesma URL + `/` (o comportamento dos gateways; quem
     segue é a política de redirects do núcleo, como manda o
     contrato da porta).
   - URL **com** barra final (ou a raiz pura com a barra
     acrescentada pelo redirect) → status **200**,
     `Content-Type: text/html; charset=utf-8`, corpo = a
     listagem renderizada pela função pura: entradas ordenadas
     por nome, nome escapado pra HTML, `href` relativo (diretório
     com `/` final), tamanho quando conhecido e o CID da entrada
     no título da linha.
5. **Erros do backend** chegam com o código nomeado que o
   backend produziu — a porta não traduz em silêncio.

### MIME por extensão (tabela fixa, pura)

`html`/`htm` → `text/html`; `txt` → `text/plain`; `md` →
`text/markdown`; `css` → `text/css`; `js` → `text/javascript`;
`json` → `application/json`; `xml` → `application/xml`;
`png` → `image/png`; `jpg`/`jpeg` → `image/jpeg`; `gif` →
`image/gif`; `svg` → `image/svg+xml`; `webp` → `image/webp`;
`ico` → `image/x-icon`; `pdf` → `application/pdf`; `mp3` →
`audio/mpeg`; `ogg` → `audio/ogg`; `wav` → `audio/wav`;
`mp4` → `video/mp4`; `webm` → `video/webm`; `wasm` →
`application/wasm`; `gz` → `application/gzip`; `zip` →
`application/zip`. Extensão é comparada sem caixa. Fora da
tabela → `application/octet-stream`.

## Erros novos (núcleo)

| Variante | Código | Saída | Quando |
|---|---|---|---|
| `InvalidCid { input }` | `ERR_INVALID_CID` | 14 | a raiz de um `ipfs://` (ou o destino de um nome) não é um CID |
| `NotFound { what }` | `ERR_NOT_FOUND` | 15 | conteúdo, componente de caminho ou nome sem destino na rede |
| `Timeout { what }` | `ERR_TIMEOUT` | 16 | a operação estourou o prazo do backend |

O restante dos erros do backend (falha de transporte, DAG
ilegível, erro interno da base) segue o padrão dos adaptadores:
`ERR_PROTOCOL` com a mensagem da base. Resolução de nome que
não produz destino é `ERR_NOT_FOUND` nomeando o nome — é a
verdade acionável pra quem chamou.

## O backend `embed` — efêmero de verdade

- **Uma operação = um nó**: cada `fetch`/`resolve_name` sobe um
  nó novo, usa e derruba. É a tradução da porta pro princípio
  da spec §7 (o nó vive uma invocação da CLI; na biblioteca,
  uma operação). Nada é reaproveitado entre chamadas, nada
  fica residente.
- **Repo temporário**: `set_path` aponta pra
  `$TMPDIR/caracol-ipfs-<pid>-<contador>`; o diretório é
  removido ao fim da operação, em sucesso e em falha. Nenhum
  estado persistente, nenhum pin (a base publica o conteúdo
  buscado no repo efêmero e ele morre junto).
- **Fio de trabalho**: o nó é assíncrono (tokio) e a porta é
  síncrona; cada operação roda numa thread própria com o seu
  runtime. O desfecho viaja por canal `std::sync::mpsc`: a
  cabeça (`File`/`Directory`/erro) primeiro — o `fetch` da
  porta espera por ela com o prazo abaixo — e os pedaços do
  corpo depois, puxados pelo `BodyStream`. Quem consome e
  abandona o fluxo fecha o canal; o fio percebe no envio
  seguinte e encerra. Ao fim, `exit_daemon` desliga o nó
  antes da limpeza do repo.
- **Prazo**: 60 segundos por operação (cabeça e resolução;
  o mesmo valor como teto ocioso entre pedaços do corpo). O
  fio aplica o mesmo prazo por dentro (`tokio::time::timeout`),
  pra um fio abandonado se encerrar sozinho logo depois do
  prazo em vez de vazar. Estouro → `ERR_TIMEOUT`. O valor é
  configuração do backend (`with_timeout`), não da CLI — a V1
  não ganha flag nova.
- **Raiz de trabalho configurável**: sob a raiz temporária do
  sistema por padrão; `with_temp_root` a desloca (a prova de
  limpeza da bancada aponta a raiz pra um diretório próprio e
  confere que nada resta dentro). O prazo segue a mesma forma
  (`with_timeout`).
- **Rede**: o nó parte com `with_default()` + TCP, escutando
  em `127.0.0.1` (porta efêmera) — quem busca é quem disca. No
  modo hermético, os pares configurados entram também como
  bootstrap do nó (além de discados): é o que põe a ponte da
  bancada na tabela de rotas da DHT local.
  - **Produção** (`EmbedBackend::default()`): depois de subir,
    `default_bootstrap()` junta o nó à DHT pública (a lista de
    bootstrap da própria base) e os provedores são descobertos
    pela DHT/bitswap da base.
  - **Hermético** (`EmbedBackend::hermetic(peers, timeout)`):
    sem bootstrap público; disca só pros pares dados
    (multiaddrs como texto). É a configuração da bancada de
    testes: dois/tres nós locais, nenhuma rede externa.
- **Provas vivas nomeadas pelo spike**: descoberta via DHT
  pública e IPNS ao vivo moram em `tests/ipfs_live.rs` como
  testes `#[ignore]` — rodam sob demanda, com prazo curto, e o
  resultado (sucesso ou a evidência do limite do ambiente) vai
  pro laudo. As equivalentes herméticas (descoberta via DHT
  local com nó-ponte e IPNS publicado/resolvido na DHT local)
  rodam na suíte normal, sem `ignore`.

## Defeito da base contornado: resolução IPNS de nome-id

Provado na bancada deste ticket (sonda com dois nós crus da
base, sem o Caracol no meio): o `resolve_ipns` do `rust-ipfs`
0.16.0 **não resolve nome-id pela DHT**. A consulta dele busca
o registro certo — um `dht_get` manual pela mesma chave
devolve o registro íntegro — mas o filtro interno descarta
todos os registros: ele deriva o peer id pra verificação de
`record.key[6..]`, que são os bytes do CID **em base36**
(texto), não os bytes do multihash do nome; a derivação falha
em silêncio e a resolução responde `No records found` com o
registro na mão. O ramo local (o próprio nó publicou) e o ramo
DNSLink não passam pelo filtro — só o caminho DHT de nome-id
está quebrado, e nenhum teste da base o exercita.

O contorno mora onde deve morar: dentro do `EmbedBackend`,
sem tocar a porta. Pra nome que parseia como peer id, o
adaptador faz a consulta ele mesmo — monta a chave DHT na
forma publicada (`/ipns/` + CIDv1 `libp2p-key` do multihash,
em base36), busca com `dht_get`, decodifica e **verifica**
cada registro com o `rust-ipns` (assinatura e validade contra
o peer id do nome), escolhe o melhor pela precedência do
protocolo e segue cadeias nome → nome com teto de saltos.
Nome de domínio segue pelo `resolve_ipns` (DNSLink). Se um dia
a base corrigir o filtro, este caminho manual sai e a
resolução volta a ser uma chamada só — o teste que o prova é
o mesmo (`embed_ipns_resolve_e_busca`).

## O que foi recusado

- **Coletar o corpo inteiro antes de responder**: destruiria o
  fluxo da porta e a memória viraria o teto do arquivo. O canal
  entrega pedaço a pedaço, como o Gemini faz com o soquete.
- **Nó compartilhado entre operações** (um singleton preguiçoso
  no processo): é um daemon disfarçado dentro da biblioteca —
  a spec §7 proíbe pelo nome.
- **Validar o CID dentro do backend**: o nó nasceria pra
  descobrir um erro de forma; fail-fast pede a validação pura
  antes, e ela é barata.
- **Gateway HTTP como atalho de busca**: a spec §7 manda nó
  embutido; gateway seria outro backend, com outra confiança.
- **Flag de timeout na CLI**: superfície nova sem pedido;
  o prazo é do backend na V1.

## Testes (o mapa do aceite)

- `tests/ipfs_pure.rs` — a parte pura: interpretação de URL
  (CID válido/inválido, caminho, barra final, percent-decoding),
  classificação de nome, tabela de MIME, renderização da
  listagem (ordem, escape, hrefs) e os códigos/saídas dos erros
  novos.
- `tests/contract_ipfs.rs` — a suíte de contrato da porta de
  backend contra o fake **e** contra o `embed` hermético; e a
  suíte da porta de protocolo (superfície `fetch`: status,
  headers, corpo) sobre o adaptador com os dois backends.
- `tests/ipfs_embed.rs` — o `embed` contra a bancada: arquivo,
  diretório com caminho, listagem, IPNS via DHT local,
  descoberta via DHT local com nó-ponte, não-encontrado,
  timeout, e a limpeza (repo temporário some; nenhum fio do
  backend resta vivo).
- `tests/ipfs_live.rs` — as provas vivas (`#[ignore]`): DHT
  pública e IPNS/DNSLink ao vivo, com prazo curto.
- A prova de CLI (registro com o adaptador IPFS hermético:
  saída, `-i` e código de saída) mora em `tests/ipfs_embed.rs`,
  junto da bancada que ela precisa — `tests/cli_run.rs` segue
  só com o fake, rápido e sem rede.
- A bancada IPFS mora em `tests/common/ipfs_bench.rs`: nó
  provedor local (arquivo, árvore de diretório e registro IPNS
  publicados) e, pro caso da DHT, um nó-ponte.
