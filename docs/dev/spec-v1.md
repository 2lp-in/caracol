# Caracol — Especificação da V1

Estado: aprovada na sabatina de 2026-12-26 (Lumen).
Documentação permanente do repo (`docs/dev/`).
Origem: nota de desenho da V1 (mesma data).

## 1. O que é

O Caracol é um cliente de linha de comando para a web distribuída:
o braço CLI do ecossistema **Agregore** (Mauve/RangerMauve). O que o
navegador faz com `fetch()` numa página, o Caracol faz no terminal,
em script e em pipeline, seguindo a semântica das bibliotecas
`*-fetch` do Mauve.

Projeto **novo, do zero**, em **Rust**, licença **GPL-3.0**. Descende
do curld (2021), que entra apenas como nota de origem — nenhum código
é herdado.

## 2. Modelo de execução

**Efêmero.** O processo nasce, resolve, entrega o conteúdo e morre,
como o curl. Não há daemon, serviço residente, gateway próprio nem
pin na V1. Estado persistente é mínimo e declarativo (configuração e
store TOFU em XDG).

## 3. Escopo da V1

### Dentro

- Esquemas: `gemini://`, `ipfs://`, `ipns://` (com DNSLink).
- Leitura (GET) nos três esquemas.
- Superfície de CLI da seção 5, honrada por inteiro: o que a CLI
  aceita, ela executa; o que um protocolo não suporta, ela recusa
  com erro explícito.
- Integração com o Agregore no **nível 1** (contrato/conformidade):
  mesma semântica de esquemas, status, headers e erros das
  bibliotecas `*-fetch`, com suíte de conformidade própria.

### Fora

- `hyper://` — fase 2, travada pelo projeto "Hypercore para Rust".
  Na V1, responde erro nomeado (`ERR_NOT_IN_V1`) indicando a fase.
- Escrita/publicação em qualquer protocolo.
- Renderização de gemtext/HTML — papel do Agregore.
- Gestão de certificados de cliente Gemini (status 60): recusa
  explícita.
- HTTP(S) — fora da V1 (candidato natural pós-V1, como base).
- Dat — fora definitivamente (o Agregore o removeu).

## 4. Arquitetura (contratos)

Na linha GOST-27 (domínio puro):

1. **Núcleo puro** — parsing de argumentos no modelo do curl, modelo
   de requisição/resposta, política de redirects e de erros. Sem I/O.
2. **Porta de protocolo** — interface única, equivalente ao contrato
   `fetch` do Mauve: pedido → status, headers, fluxo de bytes do
   corpo. Cada protocolo é um adaptador.
3. **Adaptadores V1** — `gemini`, `ipfs`.
4. **Porta de backend IPFS** — o adaptador `ipfs` depende de uma
   segunda porta com dois backends intercambiáveis, provados pela
   mesma suíte de contrato:
   - `embed` — nó IPFS embutido em Rust, **efêmero** (vive uma
     invocação). **Padrão.**
   - `daemon` — API HTTP de um Kubo já rodando. **Opcional**,
     desligado por padrão; só atua com endpoint configurado
     explicitamente.
5. **CLI** — adaptador fino: stdout binário seguro, progresso e
   diagnósticos em stderr, códigos de saída por classe de erro.
6. **Configuração** — XDG (`$XDG_CONFIG_HOME/caracol/`); toda feature
   opcional nasce **desligada por padrão** e liga por chave explícita.

### Erros

Fail-fast, no espírito da GOST: erro nomeado `ERR_*`, com o caminho
violado e mensagem acionável em stderr. Esquema desconhecido é
`ERR_UNKNOWN_SCHEME`; esquema conhecido fora da V1 é
`ERR_NOT_IN_V1`. Nada é ignorado em silêncio.

## 5. Superfície de CLI

- `caracol <url>` — GET; corpo para stdout (binário seguro).
- `-o <arquivo>` — salva o corpo em arquivo.
- `-i` — inclui linha de status e headers na saída.
- `-H "Nome: valor"` — header, onde o protocolo tiver headers.
- `-X <método>`, `-d <dados>` — onde o protocolo suportar escrita;
  na V1 (só leitura), recusa explícita onde não couber.
- `-A <agente>` — User-Agent, onde aplicável.
- `--max-redirects <n>` — teto de redirects (Gemini: padrão 5).
- `--input <texto>` — resposta ao status 10/11 do Gemini (seção 6).
- `-v`, `--version`, `-h` / `--help`.

## 6. Gemini — comportamento normativo

Espelho do `gemini-fetch` e do handler do Agregore. Conexão TLS
direta; resposta por status de dois dígitos:

- **20** — entrega o corpo com o MIME declarado.
- **30/31** — segue redirect até o teto (`--max-redirects`).
- **10** — pede input: só é atendido com `--input <texto>` (o valor
  vai como query da nova requisição). Sem a flag, erro explícito
  nomeando o pedido do servidor — sem prompt, sem esperar teclado.
- **11** — input sensível: mesma flag; o valor **nunca** aparece em
  log, stderr ou diagnóstico.
- **40/50** — erro com a mensagem do servidor.
- **60** — certificado de cliente: recusa explícita (sem gestão de
  certificados na V1).
- Gemtext é entregue **cru**.

### Confiança TLS — TOFU

- Primeira visita a um host: a impressão digital do certificado é
  guardada no store XDG.
- Visitas seguintes: divergência de certificado é fail-fast com
  `ERR_CERT_CHANGED`, mostrando a digital guardada e a apresentada.
- Aceitar certificado trocado exige ato explícito da pessoa (flag de
  aceite pontual ou remoção da entrada) — nunca automático.
- Verificação por CA está fora: certificado autoassinado é o caso
  comum do ecossistema Gemini.

## 7. IPFS — comportamento normativo

Espelho do handler do Agregore:

- `ipfs://<cid>/caminho` — resolve o caminho e entrega o
  arquivo/diretório em fluxo de bytes.
- `ipns://<nome>/caminho` — resolve o nome (incl. DNSLink) e segue
  como IPFS.
- Backend padrão `embed`: nó efêmero por invocação. A partida a frio
  (DHT sem cache quente, IPNS mais lento na primeira resolução) é
  preço aceito da V1; otimização de cache é decisão posterior,
  medida em uso real, e não pode virar daemon disfarçado.
- Backend `daemon`: mesma semântica via API do Kubo, quando
  configurado. O Caracol nunca exige um daemon.

## 8. Critérios de aceite da V1

1. `caracol gemini://<capsule>` entrega corpo e status corretos,
   incluindo redirect, input por `--input` e TOFU.
2. `caracol ipfs://` e `ipns://` entregam conteúdo nos dois backends,
   com a mesma suíte de contrato verde nos dois.
3. Erros nomeados (`ERR_*`) para: esquema desconhecido, esquema fora
   da V1, status 10 sem `--input`, certificado trocado, método não
   suportado pelo protocolo.
4. Nenhum processo resta rodando após qualquer invocação.
5. Cobertura e gates da fábrica verdes (GOST), laudos ph9 nos tickets.
