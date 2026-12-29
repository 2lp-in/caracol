# Caracol — CLI mínima (desenho)

Desenho do ticket #4: a superfície de CLI da spec §5 sobre o núcleo
do #3 (`docs/dev/nucleo-e-porta.md`). A norma é a
`docs/dev/spec-v1.md` (§§3–5); este documento registra como a CLI a
cumpre e o que ficou de fora, e por quê.

## Camadas

- `src/cli.rs` — a lógica da CLI, sem tocar em argv nem em
  descritores reais: parsing de argumentos (puro), montagem do
  `Request`, recusa explícita, despacho pelo registro com a política
  de redirects e a escrita do resultado em destinos abstratos
  (`dyn Write` para o corpo, `dyn Write` para os diagnósticos).
  Testável de ponta a ponta contra o adaptador fake.
- `src/main.rs` — o adaptador fino de I/O: lê `env::args`, resolve
  `-o` para um arquivo real (ou stdout), monta o registro e devolve
  o código de saída ao processo. Nenhuma regra mora aqui.

## Parsing (modelo do curl)

- Exatamente um URL posicional, obrigatório. Zero ou dois ou mais →
  `ERR_USAGE`.
- Flags curtas booleanas agrupam (`-iv`); flag curta com valor
  consome o resto do token (`-oarq`) ou o próximo argumento (`-o
  arq`).
- Opção longa com valor aceita `--max-redirects 3` e
  `--max-redirects=3`.
- `--` encerra as flags; tudo depois é posicional.
- Flag desconhecida, valor faltando ou valor inválido → `ERR_USAGE`
  nomeando a flag.
- `-h`/`--help` e `--version` são saídas antecipadas: texto em
  stdout e código 0, sem URL.

### Opções → `Request`

- Padrão: `GET` sem corpo.
- `-H "Nome: valor"` — repete, preserva a ordem; sem `:` ou com nome
  vazio → `ERR_USAGE`. Os headers vão no `Request`; quem os
  interpreta é o adaptador ("onde o protocolo tiver headers",
  spec §5).
- `-A <agente>` — define o header `User-Agent`, substituindo
  qualquer `User-Agent` vindo de `-H`.
- `-X <método>` — aceita os métodos do núcleo (`GET`, `HEAD`,
  `POST`, `PUT`, `DELETE`, sem distinguir caixa); outro token →
  `ERR_USAGE` nomeando o método.
- `-d <dados>` — define o corpo (bytes do argumento) e implica
  `POST` quando `-X` não foi dado, como no curl.
- `--input <texto>` — alimenta a política de input do núcleo
  (ticket #6, `docs/dev/input.md`): a resposta ao status 10/11
  do Gemini, como query da nova requisição.
- `--max-redirects <n>` — alimenta a `RedirectPolicy` (padrão 5,
  o da spec §5).
- `--accept-cert` — o aceite pontual da TOFU (ticket #7,
  `docs/dev/tofu.md`): sem valor; liga nas `Options` e quem o
  consome é o `main`, ao montar o adaptador Gemini com a store
  padrão. A CLI em si não decide confiança.

## Recusa explícita onde não cabe

Os esquemas da V1 são só-leitura (spec §3). Se o esquema da URL é
da V1 e o pedido tem método diferente de `GET` **ou** corpo
presente, a CLI recusa **antes de despachar** — o adaptador nem é
chamado — com o erro nomeado `ERR_UNSUPPORTED_METHOD` (variante nova
do modelo de erros do núcleo, com o esquema e o método no texto).
É o "método não suportado pelo protocolo" do critério de aceite 3
da spec §8. Esquema desconhecido ou de fase futura nem chega a essa
regra: o registro responde `ERR_UNKNOWN_SCHEME`/`ERR_NOT_IN_V1`.

## Despacho

O `Registry` passa a implementar `ProtocolPort` delegando a
`dispatch`, para a `RedirectPolicy` do núcleo rodar sobre o
registro inteiro: a CLI despacha uma vez e quem segue redirects é a
política, como o desenho do #3 manda.

## Saída

- Corpo em fluxo, **binário seguro** (bytes crus, sem conversão de
  texto), para stdout ou para o arquivo de `-o`. O arquivo é criado
  ao iniciar a execução; em erro de despacho, ele fica vazio.
- `-i` — antes do corpo, no **mesmo destino** do corpo: uma linha
  com o código de status, uma linha `Nome: valor` por header e uma
  linha em branco.
- `-v` — diagnósticos em stderr: a linha do pedido
  (`> GET <url>`) e a da resposta final (`< <status>`). Corpo nunca
  passa pelo stderr.
- Erros: mensagem nomeada (`ERR_*`) em stderr e nada no destino do
  corpo.
- Erro no meio do fluxo do corpo: os bytes já escritos ficam; o
  erro vai ao stderr e o código de saída é o da classe dele.

## Códigos de saída

Um código por classe de erro, estável:

| Código | Classe |
|-------:|--------|
| 0 | sucesso (inclui `-h`, `--help`, `--version`) |
| 2 | `ERR_USAGE` |
| 3 | `ERR_INVALID_URL` |
| 4 | `ERR_UNKNOWN_SCHEME` |
| 5 | `ERR_NOT_IN_V1` |
| 6 | `ERR_NO_ADAPTER` |
| 7 | `ERR_TOO_MANY_REDIRECTS` |
| 8 | `ERR_UNSUPPORTED_METHOD` |
| 9 | `ERR_PROTOCOL` |
| 10 | `ERR_IO` (abrir/escrever o destino do corpo) |
| 11 | `ERR_INPUT_REQUIRED` (status 10/11 do Gemini sem `--input`; a variante nasceu no ticket #5, a flag é do #6) |
| 12 | `ERR_INPUT_TOO_LONG` (URL respondida além do teto de 1024 bytes do protocolo; ticket #6) |
| 13 | `ERR_CERT_CHANGED` (certificado diverge da store TOFU; ticket #7) |
| 14 | `ERR_INVALID_CID` (a raiz de um `ipfs://` não é um CID; ticket #9) |
| 15 | `ERR_NOT_FOUND` (conteúdo, caminho ou nome sem destino; ticket #9) |
| 16 | `ERR_TIMEOUT` (a operação estourou o prazo do backend; ticket #9) |

## Fora deste ticket

- `--input` — era do ticket #6 (resposta ao status 10/11 do
  Gemini), entregue lá: a flag alimenta a política de input do
  núcleo (`docs/dev/input.md`), o despacho do `execute` passa
  por ela e a tabela acima ganhou o código 12.
- Adaptadores reais — Gemini é o #5, IPFS é o #9. O binário nasce
  com o registro vazio: esquema da V1 responde `ERR_NO_ADAPTER` até
  os adaptadores chegarem. A prova da CLI é contra o adaptador fake.

## Decisões recusadas

- **Biblioteca externa de parsing (clap e afins)** — dependência
  nova para uma superfície pequena e fechada; o parsing à mão mantém
  o projeto sem dependências e cada regra sob teste próprio.
- **Linha de status em formato HTTP (`HTTP/1.1 200`)** — inventaria
  um protocolo que o Caracol não fala; a linha de status do `-i` é o
  código numérico puro, como documentado acima.
- **Recusa de método dentro do `Registry`** — o registro classifica
  esquemas, não métodos; a regra "V1 é só-leitura" é da superfície
  de CLI nesta fase e mora na montagem do pedido.
