# ADR-0002 — Porta de protocolo única; integração com o Agregore no nível 1

Aprovado na sabatina de 2026-12-26 (Lumen).

**Contexto.** O código do Mauve é JS (Node/Electron); o Caracol é
Rust. Integrar tem quatro níveis possíveis: (1) contrato e
conformidade semântica; (2) sidecar Node com o código `*-fetch`;
(3) motor JS embutido no Rust; (4) núcleo Rust exposto ao Agregore
via N-API/WASM.

**Decisão.** A V1 integra **só no nível 1**: o Caracol segue a
semântica das bibliotecas `*-fetch` e prova isso com uma suíte de
conformidade. A arquitetura tem **uma porta de protocolo** (contrato
equivalente ao `fetch`), de modo que os níveis 2 e 4 plugam depois
sem reescrita, se decididos. O nível 3 está em spike separado
(projeto Hypercore para Rust, 2026-12-28) e não condiciona a V1.

**Alternativas recusadas.** Desenhar o sidecar já nos tickets da V1
(pagar agora por hipótese não testada); embutir motor JS na V1
(dependências nativas da pilha Hypercore não são JS puro).

**Consequências.** Binário Rust puro na V1; divergência do
comportamento do Agregore só por decisão registrada em ADR novo.
