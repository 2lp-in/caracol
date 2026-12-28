# Caracol — adaptador Gemini: leitura (desenho)

Desenho do ticket #5: o primeiro adaptador real da porta de
protocolo do #3 (`docs/dev/nucleo-e-porta.md`), sobre a CLI do #4
(`docs/dev/cli.md`). A norma é a `docs/dev/spec-v1.md` (§6, com §§3
e 4); este documento registra como o adaptador a cumpre, onde ficam
as fronteiras com os tickets #6 e #7, e o que foi recusado.

## Camadas

- `src/gemini.rs` — o adaptador `GeminiPort`, que implementa
  `ProtocolPort`: transporte TCP+TLS, escrita do pedido, leitura e
  interpretação da linha de status, resolução do alvo de redirect
  e o fluxo do corpo. É o primeiro módulo do crate com I/O — o
  núcleo segue puro (GOST-27); quem tem efeito colateral é o
  adaptador, como o desenho do #3 previu.
- `src/main.rs` — registra o adaptador sob o esquema `gemini`. O
  registro deixa de ser vazio; `ipfs`/`ipns` seguem respondendo
  `ERR_NO_ADAPTER` até o #9.
- `src/error.rs` — variante nova `InputRequired` (abaixo).
- `src/core.rs` — construtor novo `BodyStream::from_iterator`, para o
  corpo fluir da conexão sem bufferizar (abaixo).

## Transporte e TLS

- TCP direto para `host:porta` da URL (porta padrão **1965**),
  com timeout de 30 s para conectar, ler e escrever: cliente
  efêmero não fica pendurado (spec §2).
- TLS com **rustls 0.23**, na declaração que é o padrão da casa
  (`default-features = false`, features `aws-lc-rs`, `std`,
  `tls12`) — a mesma dos outros projetos da fábrica. O provedor
  criptográfico é o aws-lc-rs.
- **Sem verificação por CA** (spec §6: está fora; o caso comum do
  ecossistema Gemini é certificado autoassinado). A configuração do
  cliente usa um verificador próprio que aceita qualquer
  certificado apresentado, delegando só a verificação de assinaturas
  do handshake ao provedor. Nenhuma raiz pública é carregada.
- **Fronteira com o #7 (TOFU), explícita:** este verificador é o
  estado *pré-TOFU*. O #7 o substitui por pinagem de impressão
  digital (store XDG, `ERR_CERT_CHANGED` em divergência). O ponto
  de troca é um só: a função que monta a configuração do cliente
  neste módulo. Até lá, o Caracol aceita o certificado que o
  servidor apresentar — decisão registrada aqui e no laudo, não
  silenciosa.

## Pedido

- A linha do pedido é a **URL crua + CRLF**, byte a byte como a
  pessoa a digitou (`request.url.as_str()`), como manda o
  protocolo Gemini.
- Só leitura: método diferente de `GET` ou corpo presente →
  `ERR_UNSUPPORTED_METHOD` **dentro do adaptador também**. A CLI
  já recusa antes de despachar (#4); o adaptador repete a recusa
  porque a porta pode ser chamada sem a CLI.
- Autoridade malformada (host vazio, porta não numérica) →
  `ERR_INVALID_URL`.

## Resposta: a linha de status

Leitura até o primeiro `\n`, com teto de **1029 bytes** (2 de
status + espaço + 1024 de META, o teto do protocolo, + CRLF).
Linha que estoura o teto, vem vazia ou não começa com dois dígitos
→ `ERR_PROTOCOL`. O desfecho por status:

| Status | Desfecho |
|-------:|----------|
| 20 | Sucesso: `Response` com status 20, header `content-type` = META (META vazio → `text/gemini`, o padrão do protocolo) e o corpo em fluxo da conexão |
| 30/31 | `Response` com o status e o header `location` = META **resolvido para URL absoluta** contra a URL do pedido; corpo vazio. Quem segue é a política do núcleo |
| 10 | Erro `ERR_INPUT_REQUIRED` com o pedido do servidor (META) na mensagem |
| 11 | Idem, marcado como sensível na variante do erro |
| 40–59 | `ERR_PROTOCOL` com o status e o META do servidor na mensagem |
| 60–69 | `ERR_PROTOCOL` de **recusa explícita**: a classe é a de certificado de cliente, fora da V1 (sem gestão de certificados) |
| outro | `ERR_PROTOCOL` nomeando o status desconhecido |

### Status 10/11 neste ticket

Sem prompt, sem esperar teclado, sem travar: o adaptador responde
o erro nomeado `ERR_INPUT_REQUIRED` (variante nova
`InputRequired { prompt, sensitive }` do modelo de erros), com o
META do servidor — que é o pedido dele — na mensagem. Responder ao
pedido com `--input` é o ticket **#6** — entregue lá, como
política do núcleo (`docs/dev/input.md`), sem tocar neste
adaptador: o erro segue sendo o sinal, e quem responde é a
política. O campo `sensitive`
distingue o 11 do 10 desde já, para o #6 nunca ecoar o valor
respondido em log ou diagnóstico (spec §6).

### Redirect: alvo resolvido no adaptador

O núcleo só segue `Location` que seja URL absoluta (o `Url` do
núcleo exige `esquema://`), e cápsulas Gemini usam alvo relativo
com frequência (`/nova`, `outra`, `../sobe`). O adaptador resolve o
META contra a URL do pedido antes de montar o header:

- absoluto (`esquema://…`) → como veio;
- `//autoridade/caminho` → esquema do pedido + o resto;
- `/caminho` → esquema e autoridade do pedido + o caminho;
- `?query` → mesma URL, trocando a query;
- relativo → funde com o diretório do caminho do pedido e remove
  os segmentos `.`/`..` (RFC 3986 §5.2);
- fragmento (`#…`) é descartado em todos os casos: ele nunca vai
  ao fio.

A política — seguir ou não, até o teto — continua sendo do núcleo
(`RedirectPolicy`), intocada.

### Corpo em fluxo

Status 20 devolve o corpo como `BodyStream` preguiçoso sobre a
conexão TLS viva: pedaços de 16 KiB lidos sob demanda pelo
`next_chunk()` de quem consome (a CLI bombeia para stdout/arquivo).
Isso pede um construtor novo no núcleo,
`BodyStream::from_iterator(iter)`, genérico sobre qualquer iterador de
pedaços — o #9 (IPFS) usa o mesmo caminho. Erro de leitura no meio
do corpo vira item `Err(ERR_PROTOCOL …)` do fluxo, que a CLI já
diagnostica em stderr com os bytes já entregues preservados
(desenho do #4).

O fim do corpo é o **fechamento da conexão** — é o delimitador
que o protocolo Gemini define. Servidor real fecha o soquete sem
cerimônia, e o rustls devolve `UnexpectedEof` na leitura seguinte
ao último byte quando não houve `close_notify`: esse erro, e só
ele, vira fim de fluxo no iterador do corpo (é a orientação do
próprio manual do rustls para protocolos delimitados por
fechamento). Qualquer outro erro de leitura no meio do corpo é
`ERR_PROTOCOL` de verdade.

Erros de transporte (DNS, conexão recusada, falha de handshake,
EOF antes da linha de status) → `ERR_PROTOCOL` com a causa na
mensagem.

## Dependências novas

- `rustls = "0.23"` (dependência, na declaração da casa acima) —
  entra pelo registro de crates que a fábrica usa, com o
  `Cargo.lock` atualizado no commit da fase 5.
- `rcgen = "0.14"` (**dev-dependency**) — gera o certificado
  autoassinado do servidor de bancada em tempo de teste; nada de
  chave privada versionada no repo.

## Bancada de testes (hermética)

Servidor Gemini de bancada em `tests/`: sobe em `127.0.0.1` em
porta efêmera, com certificado autoassinado gerado na hora (rcgen)
e rustls no lado servidor, responde por caminho com a linha de
status e o corpo programados por cada teste e registra os pedidos
recebidos. Nenhuma rede externa: o aceite roda inteiro local.

Provas deste ticket:

- a **suíte de contrato do #3** (`caracol::contract`) rodada contra
  o adaptador de verdade: corpo íntegro (também com o servidor
  escrevendo em pedaços), status e header como vieram, porta que
  não segue redirect sozinha, erro com código nomeado;
- a política do núcleo sobre o adaptador: cadeia de redirects
  dentro do teto chega ao destino; cadeia além do teto →
  `ERR_TOO_MANY_REDIRECTS`;
- um teste por classe da tabela acima (20, 30 e 31 — inclusive com
  alvo relativo —, 10, 11, 40/50 com o META na mensagem, 60);
- o pedido no fio é a URL crua + CRLF (o servidor de bancada
  confere a linha recebida);
- recusas do adaptador: método ≠ GET, corpo presente, autoridade
  malformada, servidor inalcançável, linha de status malformada.

## Fora deste ticket

- `--input` (resposta ao 10/11) — ticket #6, entregue como
  política do núcleo (`docs/dev/input.md`).
- TOFU (store de impressões digitais, `ERR_CERT_CHANGED`) —
  ticket #7; a fronteira está desenhada acima.
- Certificado de cliente (status 60) — fora da V1 (spec §3); aqui
  é recusa explícita, não gestão.
- Renderização de gemtext — papel do Agregore; o corpo sai cru.

## Decisões recusadas

- **native-tls/OpenSSL** — a stack TLS da fábrica é rustls puro;
  trazer OpenSSL seria uma segunda pilha para manter e fugiria do
  padrão dos projetos-irmãos.
- **Seguir redirect dentro do adaptador** — seguir é política do
  núcleo desde o #3; duplicar a regra no adaptador criaria dois
  tetos e dois comportamentos.
- **META do redirect cru no header `location`** — o núcleo só
  aceita URL absoluta; cápsula real usa alvo relativo e o fetch
  quebraria com `ERR_INVALID_URL` no meio da cadeia. Resolver no
  adaptador mantém o núcleo intocado.
- **Bufferizar o corpo inteiro antes de responder** — a spec pede
  fluxo (§4: "fluxo de bytes do corpo"); bufferizar esconderia
  arquivo grande atrás de memória e atrasaria o primeiro byte.
- **Verificação por CA com raízes públicas (webpki-roots)** — fora
  da spec §6 e inútil no ecossistema de autoassinados; a confiança
  do Gemini neste desenho é a TOFU do #7, não a web PKI.
