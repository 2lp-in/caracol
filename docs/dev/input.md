# Caracol — Gemini: status 10/11 via `--input` (desenho)

Desenho do ticket #6: a resposta ao pedido de input do Gemini
(status 10/11), que o adaptador do #5 devolve como erro nomeado
`ERR_INPUT_REQUIRED` e que a CLI do #4 ainda recusa como flag
desconhecida (`ERR_USAGE`). A norma é a `docs/dev/spec-v1.md`
(§6, com §5) e o **ADR-0004** (input só por flag explícita, sem
prompt, sem eco do valor sensível); este documento registra como
a resposta é montada, onde ela mora e o que foi recusado.

## Camadas

- `src/input.rs` — **novo, núcleo puro**: a codificação do valor,
  a montagem da URL respondida e a política que responde. Sem
  I/O, como todo o núcleo (GOST-27).
- `src/error.rs` — variante nova `InputTooLong`
  (`ERR_INPUT_TOO_LONG`), pro teto da URL respondida.
- `src/cli.rs` — a flag `--input` de verdade: `Options.input`,
  parsing nas duas formas, despacho pela política nova e o
  código de saída da classe nova.
- `src/redirect.rs` — as peças do laço de redirects
  (`redirect_location`, `next_request`) viram `pub(crate)`: a
  política de input reusa as regras do #3 em vez de copiá-las.

## A resposta

O adaptador não muda: status 10/11 continua virando
`CaracolError::InputRequired { prompt, sensitive }` — o
adaptador não conhece a flag, e a porta pode ser chamada sem a
CLI. Quem responde é a **política de input do núcleo**
(`InputPolicy`), irmã da política de redirects:

- `InputPolicy { input: Option<String>, redirects:
  RedirectPolicy }`, com `follow(port, request)` dirigindo o
  laço de sessão do núcleo (`redirect::drive`, compartilhado
  com a política de redirects): busca; redirect segue pelas
  regras do #3 (teto único pra invocação inteira, a resposta
  **não** zera o contador); erro `InputRequired` com valor
  presente e ainda não respondido → monta o pedido respondido
  e continua o laço.
- O pedido respondido sai do pedido **corrente** — a URL que de
  fato recebeu o 10/11, mesmo depois de redirects — com o
  método, os headers e o corpo do corrente preservados (na V1,
  GET sem corpo, pela recusa do #4).
- **Responde-se uma única vez.** Se a resposta também voltar
  10/11, o `ERR_INPUT_REQUIRED` propaga: servidor que repete o
  pedido recebe o erro nomeado, não um laço.
- Sem a flag (`input: None`), o comportamento é o de hoje: o
  erro nomeado sobe direto, sem prompt e sem espera de teclado.

### A URL respondida

- É a mesma URL + `?` + o valor **percent-encoded**: a query da
  nova requisição, como manda a spec §6.
- Codificação RFC 3986 estrita: passam crus só os
  não-reservados (`A–Z`, `a–z`, `0–9`, `-`, `.`, `_`, `~`);
  todo o resto vira `%XX` maiúsculo dos bytes UTF-8 do valor.
  Espaço é `%20`, **nunca** `+` — query de Gemini não é corpo
  de formulário (`application/x-www-form-urlencoded`).
- **Teto de 1024 bytes** sobre a URL respondida inteira (o teto
  que o protocolo Gemini impõe à URL do pedido). Estourou →
  `ERR_INPUT_TOO_LONG`, nomeando o tamanho e o teto, **antes**
  de qualquer nova requisição sair.
- A URL respondida **nunca** entra em mensagem de erro: se a
  remontagem do pedido falhar, o erro não carrega a URL — o
  valor de um 11 não vaza nem na forma codificada (decodificar
  `%XX` é trivial).

## Sigilo do status 11

O valor respondido — cru ou codificado — não aparece em
**nenhuma** saída do cliente:

- **stderr e diagnóstico `-v`**: a linha `> GET <url>` que a
  CLI imprime é a do pedido **original**, montado antes da
  política rodar; a URL respondida nasce dentro da política e
  nunca é impressa. Erros nomeados carregam o pedido do
  servidor (o META do 10/11), nunca o valor.
- **corpo**: o que o servidor devolver é problema dele; o
  cliente não ecoa o valor por conta própria.
- A prova é teste hermético contra a bancada TLS do #5:
  status 11 respondido com `-v` ligado, capturando diagnóstico
  e corpo, e o caminho do 11 repetido (que termina em erro) —
  o segredo não aparece em nenhuma das saídas.

O que vai ao fio é outra história: a URL respondida **é** o
pedido, e o servidor a recebe — sobre TLS, como todo o resto
do Gemini.

## CLI

- `--input <texto>` e `--input=<texto>`; sem valor →
  `ERR_USAGE` nomeando a flag, como as demais opções com valor.
- `execute` despacha sempre pela `InputPolicy` (com ou sem a
  flag; sem ela, o comportamento é idêntico ao de hoje).
- Código de saída novo: **12** pra `ERR_INPUT_TOO_LONG`. O 11
  (`ERR_INPUT_REQUIRED`) segue como está desde o #5.
- O texto de ajuda ganha a linha da flag e o código novo.

## Suíte de testes

- **Puras** (`tests/input_pure.rs`): a codificação (espaço,
  `&`, `=`, `%`, UTF-8 multibyte, não-reservados intactos), a
  montagem da URL respondida e o teto nos dois lados da
  fronteira (1024 passa, 1025 é `ERR_INPUT_TOO_LONG`).
- **Política contra porta de bancada de testes**: 10
  respondido chega à URL respondida; 10 sem valor propaga o
  erro; 10 respondido que repete 10 propaga o erro (uma
  resposta só); redirect antes do 10 responde na URL final;
  teto estou
...[truncated 2867 chars]