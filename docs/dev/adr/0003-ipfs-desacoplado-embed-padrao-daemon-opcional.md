# ADR-0003 — IPFS desacoplado: backend embutido efêmero padrão, daemon opcional

Aprovado na sabatina de 2026-12-26 (Lumen).

**Contexto.** Um daemon IPFS residente tem custo alto de existir
(processo, repo, conexões, exista pedido ou não). No Agregore, o
IPFS é embutido no processo. A proposta inicial (só via daemon Kubo)
tornaria o daemon dependência obrigatória de um comando que devia
ser efêmero como o curl.

**Decisão.** O cliente IPFS é uma **porta com dois backends**,
provados pela mesma suíte de contrato: `embed` (nó embutido em
Rust, efêmero, vive uma invocação) como **padrão**; `daemon` (API
HTTP de um Kubo existente) como **opcional**, desligado por padrão,
só com endpoint configurado. Sem serviço, sem gateway próprio, sem
pin na V1.

**Alternativas recusadas.** Daemon como único caminho (recusado por
Lumen); embutido sem porta (perderia o aproveitamento de um Kubo
existente e a troca futura de base).

**Consequências.** A partida a frio do nó efêmero (DHT fria, IPNS
sem cache) é preço aceito e documentado; a escolha da base Rust do
backend `embed` vira levantamento técnico (ticket próprio) antes da
implementação.
