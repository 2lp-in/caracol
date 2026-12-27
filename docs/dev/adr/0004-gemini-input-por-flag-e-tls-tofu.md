# ADR-0004 — Gemini: input por flag explícita e TLS por TOFU

Aprovado na sabatina de 2026-12-26 (Lumen).

**Contexto.** O Gemini tem dois pontos sem resposta no Agregore
hoje: status 10/11 (o servidor pede input) e confiança de
certificado (autoassinado é o caso comum; CA não resolve).

**Decisão.** (a) Status 10/11 só é atendido com a flag
**`--input <texto>`**; sem ela, erro explícito nomeando o pedido do
servidor — nada de prompt interativo nem espera de teclado; o valor
de um status 11 nunca é ecoado em log/stderr. (b) Confiança TLS por
**TOFU**: guarda-se a impressão digital do certificado na primeira
visita (store XDG); divergência posterior é fail-fast
(`ERR_CERT_CHANGED`, mostrando as duas digitais); aceitar troca é
ato explícito da pessoa, nunca automático.

**Alternativas recusadas.** Prompt interativo no status 10 (quebra
script e pipeline); verificação por CA (quebraria o ecossistema de
certificados autoassinados); aceitar qualquer certificado
(renunciaria à única proteção disponível).

**Consequências.** Comportamento determinístico em automação; o
store TOFU é o único estado persistente do backend Gemini.
