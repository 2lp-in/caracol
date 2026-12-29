# Núcleo puro e porta de protocolo — desenho (ticket #3)

Referência normativa: `docs/dev/spec-v1.md` §3–§4 e ADR-0002. Este
documento registra o desenho da API do núcleo que os adaptadores
(#5 Gemini, #9 IPFS) e a CLI (#4) consomem.

## Princípio

Domínio puro (GOST-27): o núcleo **não faz I/O**. Ele define tipos,
a porta de protocolo, o registro de esquemas, a política de
redirects e o modelo de erros. Quem faz I/O são os adaptadores, que
implementam a porta; em teste, um adaptador fake em memória prova o
contrato.

## Tipos do núcleo (`caracol::core`)

- **`Url`** — parsing mínimo e puro: `esquema://resto`. Valida o
  esquema (minúsculas ASCII, dígitos, `+`, `-`, `.`) e guarda o
  restante opaco; quem interpreta o restante é o adaptador do
  esquema. URL malformada → `ERR_INVALID_URL`.
- **`Method`** — `Get`, `Head`, `Post`, `Put`, `Delete`, com
  `as_str()` no formato do fio.
- **`Request`** — `url: Url`, `method`, `headers: Vec<(String,
  String)>`, `body: Option<Vec<u8>>`. Construída por
  `Request::new(url)` (GET, sem corpo) e ajustada por builder
  (`with_method`, `with_header`, `with_body`).
- **`Response`** — `status: u16`, `headers`, `body: BodyStream`.
- **`BodyStream`** — fluxo de bytes do corpo: iterador encaixotado
  de `Result<Vec<u8>, CaracolError>`, com `next_chunk()` e
  `collect()` (concatena os pedaços, propagando o primeiro erro).
  É o equivalente ao corpo em fluxo do contrato `fetch`.

## Erros (`caracol::error`)

`CaracolError` é um enum fechado; todo erro tem **código nomeado**
(`code() -> &'static str`) e `Display` no formato
`ERR_CODIGO: mensagem`, no espírito fail-fast da GOST:

| Código | Quando |
|---|---|
| `ERR_UNKNOWN_SCHEME` | esquema fora da tabela de classificação |
| `ERR_NOT_IN_V1` | esquema conhecido, fora da V1 (hoje: `hyper`, fase 2) |
| `ERR_NO_ADAPTER` | esquema da V1 sem adaptador registrado |
| `ERR_INVALID_URL` | URL sem `esquema://` ou esquema inválido |
| `ERR_TOO_MANY_REDIRECTS` | cadeia de redirects além do teto |
| `ERR_INVALID_CID` | a raiz de um `ipfs://` não é um CID (ticket #9) |
| `ERR_NOT_FOUND` | conteúdo, caminho ou nome sem destino na rede (ticket #9) |
| `ERR_TIMEOUT` | a operação estourou o prazo do backend (ticket #9) |
| `ERR_PROTOCOL` | erro devolvido por um adaptador (com mensagem dele) |

## Porta de protocolo (`caracol::port`)

```rust
pub trait ProtocolPort {
    fn fetch(&self, request: &Request) -> Result<Response, CaracolError>;
}
```

Um método só, síncrono, sem I/O no núcleo: é o contrato `fetch` do
Mauve reduzido ao essencial (pedido → status, headers, fluxo de
bytes). A porta **não** segue redirects: devolver a resposta crua é
o contrato; seguir é política do núcleo (abaixo).

## Registro de esquemas (`caracol::registry`)

- **Classificação** (`classify`): `gemini`, `ipfs`, `ipns` →
  `SchemeClass::V1`; `hyper` → `SchemeClass::Future { phase: 2 }`;
  qualquer outro → `SchemeClass::Unknown`.
- **`Registry`** associa esquema → `Box<dyn ProtocolPort>`.
  `dispatch(request)` classifica **antes** de despachar:
  desconhecido → `ERR_UNKNOWN_SCHEME`; futuro → `ERR_NOT_IN_V1`
  nomeando a fase; V1 sem adaptador → `ERR_NO_ADAPTER`; V1 com
  adaptador → `port.fetch(request)`.

## Política de redirects (`caracol::redirect`)

`RedirectPolicy { max_redirects }` (padrão **5**, o teto do Gemini
na spec §5). `follow(port, request)` executa o pedido e, enquanto a
resposta for redirect (status 301, 302, 303, 307, 308, 30 ou 31
**com** header `Location`), repete o pedido pro destino — trocando
pra GET e descartando o corpo em 303, como no HTTP. Esgotado o teto
com outro redirect pela frente → `ERR_TOO_MANY_REDIRECTS`. Resposta
sem `Location` não é redirect, mesmo com status de redirect.

## Fake e suíte de contrato (`caracol::fake`, `caracol::contract`)

- **`FakePort`** (em memória): rotas URL → resposta programada,
  filas de respostas por URL (pra cadeias de redirect), divisão do
  corpo em pedaços configurável e registro dos pedidos recebidos.
- **Suíte de contrato** (`contract`): funções de asserção genéricas
  sobre qualquer `ProtocolPort` — corpo íntegro e na ordem, status e
  headers devolvidos como vieram, erro do adaptador propagado sem
  tradução silenciosa, porta não segue redirect sozinha. Os testes
  do fake rodam a suíte agora; os adaptadores reais (#5, #9) rodam
  **a mesma suíte** contra si.

## Fora deste ticket

Parsing da linha de comando (#4), adaptadores reais (#5, #9),
backend IPFS (#9/#10) e qualquer I/O.
