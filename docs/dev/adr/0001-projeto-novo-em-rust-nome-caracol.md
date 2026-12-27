# ADR-0001 — Projeto novo em Rust, nome Caracol

Aprovado na sabatina de 2026-12-26 (Lumen).

**Contexto.** O curld (2021, Node) era um protótipo quebrado: entry
points inexistentes, dependências não declaradas, flags aceitas e
descartadas, IPFS só com IPNS. A ideia original — CLI de suporte ao
Agregore, sobre as bibliotecas `*-fetch` do Mauve — segue válida.

**Decisão.** O Caracol é um **projeto novo, do zero**, em **Rust**,
licença **GPL-3.0**, repo novo na Gambi sob o ciclo completo da
fábrica. O nome é **Caracol em tudo** (projeto, repo, pacote, binário
`caracol`); o curld entra só como nota de origem. Sem alias entre os
nomes.

**Alternativas recusadas.** Manter JS/Node (recusado por Lumen);
porte/tradução do código antigo (herança sem benefício, trocando
nome e linguagem); manter o nome curld (perdia-se a identidade do
projeto na família da Tulipa; a descoberta pela função é coberta
pelo subtítulo "a curl for the distributed web").

**Consequências.** Dia Zero pelo rito da fábrica; nenhuma dívida do
protótipo é herdada; a linhagem fica registrada na documentação e no
README (≤ 50 linhas).
