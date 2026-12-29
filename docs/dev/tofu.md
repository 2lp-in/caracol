# Caracol — Gemini: confiança TLS por TOFU (desenho)

Desenho do ticket #7: a confiança de certificado do Gemini, que
o adaptador do #5 deixou marcada como fronteira ("pré-TOFU") em
`docs/dev/gemini.md`. A norma é a `docs/dev/spec-v1.md` (§6,
"Confiança TLS — TOFU") e o **ADR-0004**: primeira visita pina,
divergência é fail-fast, aceitar troca é ato explícito da pessoa
e verificação por CA está fora. Este documento registra o formato
da store, o mecanismo de aceite e o que foi recusado.

## Camadas

- `src/tofu.rs` — **novo**: a digital, a store e a decisão.
  Digital, parsing, serialização e decisão são funções puras;
  a leitura/escrita do arquivo é uma casca fina sobre elas.
- `src/gemini.rs` — o verificador do rustls deixa de aceitar
  qualquer certificado (`AcceptAnyCert`, do #5) e passa a
  consultar a store pela fronteira que o #5 marcou: a função
  que monta a configuração do cliente. O desfecho da consulta
  viaja num slot compartilhado entre o verificador e o
  `connect`, que completa o handshake de forma ansiosa e só
  então pina, atualiza ou traduz a recusa no erro nomeado.
- `src/error.rs` — variante nova `CertChanged`
  (`ERR_CERT_CHANGED`), carregando host, digital guardada e
  digital apresentada.
- `src/cli.rs` — flag nova `--accept-cert` (sem valor), campo
  `accept_cert` nas `Options` e código de saída novo **13**.
- `src/main.rs` — monta o `GeminiPort` com a flag das opções;
  o adaptador registrado segue sendo um só.

## A digital

- **SHA-256 hexadecimal minúsculo** dos bytes DER do certificado
  folha (end-entity) apresentado no handshake.
- Calculada com o `aws-lc-rs`, que já está no `Cargo.lock` como
  provedor do rustls — nenhuma dependência nova entra na árvore;
  o crate vira dependência direta na mesma versão (1.20.0).

## A store

- Arquivo único: `$XDG_DATA_HOME/caracol/known_hosts`. Sem
  `XDG_DATA_HOME` (ou com valor não absoluto, que a base XDG
  manda ignorar), cai pra `$HOME/.local/share/caracol/
  known_hosts`. É o **único** estado persistente do backend
  Gemini (spec §6); nada de store em config, cache ou state.
- Formato texto, uma entrada por linha: `host:porta <digital>`.
  Host IPv6 vai entre colchetes (`[::1]:1965`), pra chave ser
  legível e não ambígua. Linhas em branco e começando com `#`
  são ignoradas na leitura; a escrita é determinística
  (entradas ordenadas pela chave, uma por linha).
- Store malformada (linha sem o par chave/digital, digital que
  não é um SHA-256 hex) é **fail-fast** `ERR_PROTOCOL` nomeando
  a linha: estado de confiança ilegível não vira "primeira
  visita" em silêncio.
- A escrita cria o diretório se faltar, escreve em arquivo
  temporário no mesmo diretório e renomeia por cima: uma store
  meio-escrita nunca é o estado que a próxima invocação lê.
- **Remover a entrada é o segundo aceite explícito**: apagar a
  linha do host (ou o arquivo) faz a próxima visita ser uma
  primeira visita de novo — documentado aqui e na ajuda.

## A decisão (por conexão)

O verificador recebe a chave `host:porta` da conexão e a digital
apresentada, lê a store e decide — a decisão é função pura:

| Store | `--accept-cert` | Desfecho |
|-------|------------------|----------|
| sem entrada | — | aceita o handshake; **pina depois** do handshake bom |
| entrada igual | — | segue, sem tocar na store |
| entrada diferente | não | handshake **recusado**; `ERR_CERT_CHANGED` |
| entrada diferente | sim | aceita; **atualiza** a entrada depois do handshake bom |

Detalhes que importam:

- **Pinar é depois do handshake, nunca durante.** O verificador
  só registra a intenção no slot compartilhado; quem persiste é
  o `connect`, depois que o handshake completa com sucesso
  (`complete_io` ansioso, antes de qualquer byte do pedido ir ao
  fio). Handshake que quebra no meio não pina nada — nem na
  primeira visita, nem no aceite pontual.
- **Divergência sem aceite derruba o handshake.** O verificador
  devolve erro pro rustls (nenhum pedido sai) e o slot guarda o
  par de digitais; o `connect` traduz o desfecho no
  `ERR_CERT_CHANGED` nomeado, com a digital guardada e a
  apresentada na mensagem, e a store **fica intacta**.
- As assinaturas do handshake seguem verificadas de verdade
  contra a chave do certificado apresentado, como no #5 — a
  TOFU decide *qual* certificado esperar de cada host, não se a
  conversa é íntegra.
- Falha ao ler/gravar a store é `ERR_PROTOCOL` com a causa:
  sem store confiável não há fetch, e o motivo não se esconde.

## CLI

- `--accept-cert` — aceite **pontual**: vale pra invocação
  inteira (todos os hosts visitados nela, redirects incluídos),
  não grava preferência nenhuma e não muda o comportamento da
  próxima invocação sem a flag. Com valor (`--accept-cert=x`) →
  `ERR_USAGE`, como as outras flags sem valor.
- Sem a flag, nada muda na superfície: a primeira visita de cada
  host pina em silêncio (é o comportamento normal da TOFU, não
  um aviso) e a divergência sai com código **13** e o
  `ERR_CERT_CHANGED` em stderr, nomeando o remédio (a flag ou a
  remoção da entrada).
- O `-v` pode mostrar a digital apresentada; **nunca** mostra
  conteúdo que não seja público — digitais são públicas por
  natureza (são o que o servidor apresenta a qualquer um).

## Bancada de testes

A bancada TLS do #5 (`tests/common`) ganha **rotação de
certificado no mesmo host:porta**: `rotate_certificate()` gera
um certificado novo (rcgen) e troca a configuração que as
próximas conexões recebem, devolvendo a digital nova; a digital
corrente é consultável por `certificate_fingerprint()`. Cada
prova usa a **sua** store temporária (diretório único por
teste), nunca a store real de quem roda a suíte.

Provas deste ticket:

- **puras** (`tests/tofu_pure.rs`): a digital confere com o
  SHA-256 conhecido de um DER fixo; parsing e serialização
  (ida e volta, comentários, IPv6, store malformada); o caminho
  da store (XDG absoluto, XDG relativo ignorado, fallback pro
  HOME); a tabela de decisão inteira.
- **contra a bancada** (`tests/tofu_gemini.rs`): primeira
  visita pina e entrega o corpo; segunda visita com o mesmo
  certificado passa sem tocar na store; certificado trocado →
  `ERR_CERT_CHANGED` com as duas digitais e a store intacta;
  aceite pontual passa e atualiza a entrada; entrada removida
  volta a ser primeira visita; handshake quebrado não pina.
- **CLI e binário**: parsing da flag (com e sem valor), código
  13 no binário com o erro nomeado em stderr, e o aceite pelo
  binário com `--accept-cert` ponta a ponta.

## Fora deste ticket

- Certificado de cliente (status 60) — segue recusa explícita,
  fora da V1 (spec §3).
- Gestão de confiança pela configuração (`$XDG_CONFIG_HOME`) —
  a spec §4 reserva a config pra features opcionais; a TOFU é o
  comportamento padrão do protocolo, não uma feature opcional.
- Vários certificados válidos por host (rotação programada com
  sobreposição) — a store é uma digital por host:porta; rotação
  legítima se resolve com o aceite pontual.

## Decisões recusadas

- **Aceitar e avisar (soft-fail)** — divergência que só avisa
  treina a pessoa a ignorar o aviso; a spec manda fail-fast.
- **Pinar dentro do verificador, na hora da apresentação** —
  pinaria certificado de handshake que depois quebra; o slot +
  handshake ansioso separa "apresentado" de "estabelecido".
- **Verificação por CA como reforço opcional** — fora da spec
  §6; misturar as duas confianças criaria um terceiro desfecho
  (CA válida mas digital trocada) sem dono.
- **Store em JSON/binário** — o formato de linhas é o que a
  pessoa edita à mão pra exercer o segundo aceite (remover a
  entrada); estado de confiança tem que ser auditável a olho.
- **Flag de aceite permanente (`--trust-always`)** — aceite que
  se repete sozinho deixa de ser ato explícito; o aceite é
  pontual por desenho do ADR-0004.
