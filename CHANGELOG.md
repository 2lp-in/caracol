# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-29

### Features
- feat(gemini): TLS TOFU — store XDG, ERR_CERT_CHANGED, aceite explícito (closes #7 - ph9)
- **gemini:** TOFU do Gemini: módulo tofu (digital SHA-256 via aws-lc-rs já no lock, store XDG known_hosts com parsing/serialização/decisão puros e escrita atômica com temporário único), verificador rustls consulta a store e registra o desfecho em slot, connect com handshake ansioso pina/atualiza só após handshake bom e traduz divergência em ERR_CERT_CHANGED, flag --accept-cert na CLI com saída 13, docs atualizados; bancada: helper renomeado e bench_server_config virou teste de verdade da bancada (a guarda de vermelho o extraiu do diff da ph4); 228/228 testes verdes mais o teste da bancada (ref #7 - ph5)
- Gemini: status 10/11 via --input (query, teto 1024, sigilo do 11) (closes #6 - ph9)
- status 10/11 respondido via --input: módulo input do núcleo (percent-encoding RFC 3986 estrito, URL respondida com teto de 1024 e ERR_INPUT_TOO_LONG, InputPolicy com resposta única sobre o laço de redirects reusando as peças do redirect.rs), variante InputTooLong no modelo de erros, flag --input ligada na CLI com saída 12, asserção assert_input_required na suíte de contrato e docs atualizados; teste do #4 com a premissa expirada reescrito (ref #6 - ph5)
- adaptador Gemini de leitura (TLS, status 20/30/40/50/60) (closes #5 - ph9)
- adaptador Gemini de leitura: rustls 0.23 sem CA (pré-TOFU do #7), URL crua + CRLF, tabela de status da spec §6 com ERR_INPUT_REQUIRED pro 10/11, redirect relativo resolvido no adaptador, corpo em fluxo via BodyStream::from_iter e registro no binário (ref #5 - ph5)
- CLI mínima sobre a porta (flags da spec, -o, -i, códigos ERR_*) (closes #4 - ph9)
- CLI mínima: parsing no modelo do curl, montagem do pedido com recusa ERR_UNSUPPORTED_METHOD, execução sobre o registro com redirects e códigos de saída por classe de erro (ref #4 - ph5)
- núcleo puro, porta de protocolo e registro de esquemas (closes #3 - ph9)
- núcleo puro, porta de protocolo, registro de esquemas, redirects, fake e suíte de contrato (ref #3 - ph5)

### Refactoring
- **gemini:** slot TOFU com leitura única do desfecho: slot_cert_changed e slot_failure viram slot_error só, consumido pelo connect (erro de handshake) e pelo persist_decision (pós-handshake), sem mudança de comportamento — suíte verde e clippy limpo (ref #7 - ph6)
- laço de sessão único em redirect::drive: RedirectPolicy::follow e InputPolicy::follow delegam ao mesmo laço (redirects até o teto e, com valor, a resposta única ao ERR_INPUT_REQUIRED), sem mudança de comportamento — 196/196 verdes, fmt e clippy limpos (ref #6 - ph6)
- correção da refatoração: chave excedente do fechamento antigo removida, suíte de volta a 129/129 (ref #5 - ph6)
- tabela de status extraída do fetch pra respond, escrita do pedido pra write_request e split_authority_path enxuto, sem mudança de comportamento (ref #5 - ph6)
- bombeamento do corpo e diagnóstico de erro do núcleo extraídos do execute, sem mudança de comportamento (ref #4 - ph6)
- busca de header compartilhada e montagem do próximo pedido extraída no redirect (ref #3 - ph6)

### Documentation
- veredito do spike: base do IPFS embed é o rust-ipfs (dariusc93), ADR-0005 (ref #8 - ph3)
- **gemini:** desenho da confiança TLS por TOFU em docs/dev/tofu.md: store XDG em known_hosts (host:porta + SHA-256 do DER), decisão pura (pina após handshake bom, divergência recusa, aceite pontual atualiza), slot entre verificador e connect com handshake ansioso, flag --accept-cert e saída 13 pro ERR_CERT_CHANGED (ref #7 - ph3)
- desenho do status 10/11 via --input em docs/dev/input.md: política de input do núcleo (InputPolicy sobre o laço de redirects), percent-encoding RFC 3986 estrito, teto de 1024 bytes com ERR_INPUT_TOO_LONG, resposta única na URL corrente e sigilo do valor do 11 provado por teste (ref #6 - ph3)
- desenho do adaptador Gemini em docs/dev/gemini.md: rustls sem CA (pré-TOFU do #7), tabela de status da spec §6, ERR_INPUT_REQUIRED pro 10/11, redirect relativo resolvido no adaptador e corpo em fluxo com BodyStream::from_iter (ref #5 - ph3)
- desenho da CLI mínima em docs/dev/cli.md: parsing no modelo do curl, recusa explícita de método, códigos de saída por classe de erro (ref #4 - ph3)
- desenho do núcleo puro e da porta de protocolo em docs/dev/nucleo-e-porta.md (ref #3 - ph3)
- Documentação permanente inicial: spec da V1 e ADRs em docs/ (closes #2 - ph9)
- spec da V1 e ADRs 0001-0004 em docs/dev (ref #2 - ph3)

### Testing
- mutação do diff (cargo-mutants 27.1.0 direto, TMPDIR fora do tmpfs; cccp mutate defeituoso, cccp#238/#244/#250): a baseline da rodada 1 expôs corrida real — testes dos tickets #5/#6 usavam GeminiPort::new() e piniam na store XDG compartilhada, e porta efêmera reusada herdava pin de outro servidor (CertChanged espúrio); correção: porta_isolada() e XDG isolado por teste nas suítes de bancada, store real limpa dos pins de bancada e timeout de leitura da bancada de 1 s pra 10 s (handshake sob carga era derrubado). Rodada 1 do diff: 60 mutantes, 49 mortos, 8 inviáveis, 3 escapados (braço Failed do slot_error, guarda NotFound do Store::load, is_empty); correções: provas da store malformada ponta a ponta, load em diretório e store não-vazia. Rodadas finais por arquivo: tofu.rs 38 mutantes, 36 mortos, 2 inviáveis, 0 escapados (o && de valid_fingerprint escapou na primeira final e ganhou provas dos dois lados); gemini.rs parcial interrompida por SIGTERM da VM com 0 escapados em 34 e o braço Failed morto; consolidado do diff: 0 escapados, 0 timeouts (ref #7 - ph7)
- suíte da TOFU: funções puras (digital SHA-256, parsing/serialização da store, caminho XDG, tabela de decisão), bancada TLS com rotação de certificado no mesmo host:porta e provas ponta a ponta (pina, casa, troca com ERR_CERT_CHANGED e store intacta, aceite pontual atualiza, entrada removida, handshake quebrado não pina, binário com saída 13), CLI da flag --accept-cert (vermelho: módulo tofu inexistente) (ref #7 - ph4)
- mutação do diff (cargo-mutants 27.1.0 direto, TMPDIR fora do tmpfs; cccp mutate defeituoso, cccp#238/#244/#250): rodada 1 com 34 mutantes, 1 escapado (assert_input_required substituída por () sem meta-teste) e 1 timeout (+= virando *= no contador do laço); correções: meta-testes should_panic da asserção de contrato (fake e bancada), drive reestruturado em for sobre degraus com fetch_maybe_answered (sem aritmética de contador) e testes da resposta com teto zero; rodada final nos arquivos corrigidos: 7 mutantes, 0 escapados, 0 timeouts; consolidado do diff: 0 escapados, 0 timeouts (ref #6 - ph7)
- suíte do status 10/11 via --input: funções puras (codificação e teto de 1024), política contra porta de bancada (resposta única, redirect antes/depois, tetos), ponta a ponta na bancada TLS com prova de sigilo do 11, CLI (parsing, códigos 0/11/12) e casos 10/11 na suíte de contrato (vermelho: módulo input inexistente) (ref #6 - ph4)
- mutação do diff: rodada 1 com 72 mutantes, 8 escapados e 6 timeouts — helpers puros do adaptador públicos e testados direto (autoridade, porta, linha de status, resolução), teto exato da linha de status, corpo corrompido no meio do fluxo e pedaço de 16 KiB observável; rodada final: 72 mutantes, 62 mortos, 10 inviáveis, 0 escapados, 0 timeouts (cargo-mutants direto sobre o diff, TMPDIR fora do tmpfs; cccp mutate segue defeituoso, cccp#238/#244/#250) (ref #5 - ph7)
- suíte do adaptador Gemini: bancada TLS hermética (rustls+rcgen), contrato do #3 contra o adaptador, classes de status da spec §6, redirect relativo e recusas (vermelho: módulo gemini inexistente) (ref #5 - ph4)
- mutação rodada 1: 99 mutantes, 7 escapados e 11 timeouts — parsing reescrito sobre iterador (sem aritmética de índices), redundância de -h/--help/--version removida e testes pros métodos PUT/DELETE e pro hífen posicional (ref #4 - ph7)
- suíte da CLI: parsing no modelo do curl, execução contra o fake, recusa de método e binário ponta a ponta (vermelho: módulo cli inexistente) (ref #4 - ph4)
- mutação do diff: 70 mutantes, 0 escapados — meta-testes do contrato, next_chunk, fatiamento observável e laço limitado (ref #3 - ph7)
- suíte do núcleo e da porta: tipos, registro, contrato contra o fake e redirects (ref #3 - ph4)

### Maintenance
- **gemini:** TLS TOFU (store XDG, ERR_CERT_CHANGED, aceite explícito)' (#20) from feat/7-tls-tofu-store-xdg-err-cert-changed-aceite-expli into main
- higiene da fase 8: fmt --check e clippy -D warnings verdes (cccp hygiene); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime (core.hooksPath=/dev/null), verde no CI (ref #7 - ph8)
- **gemini:** status 10/11 via --input' (#19) from feat/6-status-10-11-via-input into main
- higiene da fase 8: fmt --check e clippy -D warnings verdes (cccp hygiene); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime (core.hooksPath=/dev/null), verde no CI (ref #6 - ph8)
- **gemini:** adaptador Gemini — leitura (20, 30/31, 40/50, 60)' (#18) from feat/5-adaptador-gemini-leitura-20-30-31-40-50-60 into main
- higiene da fase 8: fmt e clippy -D warnings verdes; BodyStream::from_iter renomeado pra from_iterator (clippy::should_implement_trait); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime, verde no CI (ref #5 - ph8)
- CLI mínima sobre a porta (flags da spec, -o, -i, códigos ERR_*)' (#17) from feat/4-cli-minima-sobre-a-porta-flags-da-spec-o-i-co into main
- higiene da fase 8: fmt, clippy -D warnings e check (34/35 local; KOLLONTAI-018 é artefato do runtime, verde no CI) (ref #4 - ph8)
- núcleo puro, porta de protocolo e registro de esquemas' (#16) from feat/3-nucleo-puro-porta-de-protocolo-e-registro-de-esquemas into main
- higiene da fase 8: fmt, clippy -D warnings e check (ref #3 - ph8)
- documentação permanente inicial — spec da V1 e ADRs 0001–0004 em docs/' (#14) from docs/2-documentacao-permanente-inicial-spec-da-v1-e-adrs-0001-0004-em-docs into main
- atualiza branch do #2 com a main pos-#13 (banner + workflow GitHub) (ref #2)
- **init:** Dia Zero — anatomia do repo (GOST), LICENSE GPL-3.0, README, CI, .gost/' (#13) from chore/1-dia-zero-anatomia-do-repo-gost-license-gpl-3-0-readme-ci-gost into main
- workflow de checks no GitHub (modelo canônico) (ref #2)
- workflow de checks no GitHub (modelo canônico) (ref #1)
- Dia Zero do Caracol: anatomia GOST completa e auditada (closes #1 - ph9)
- lockfile inicial do workspace (ref #1)
- **site:** banner institucional do projeto (ref #1)
- anatomia inicial do repo (Dia Zero) (ref #1)

## [0.2.0] - 2026-12-28

### Features
- **gemini:** TOFU do Gemini: módulo tofu (digital SHA-256 via aws-lc-rs já no lock, store XDG known_hosts com parsing/serialização/decisão puros e escrita atômica com temporário único), verificador rustls consulta a store e registra o desfecho em slot, connect com handshake ansioso pina/atualiza só após handshake bom e traduz divergência em ERR_CERT_CHANGED, flag --accept-cert na CLI com saída 13, docs atualizados; bancada: helper renomeado e bench_server_config virou teste de verdade da bancada (a guarda de vermelho o extraiu do diff da ph4); 228/228 testes verdes mais o teste da bancada (ref #7 - ph5)
- Gemini: status 10/11 via --input (query, teto 1024, sigilo do 11) (closes #6 - ph9)
- status 10/11 respondido via --input: módulo input do núcleo (percent-encoding RFC 3986 estrito, URL respondida com teto de 1024 e ERR_INPUT_TOO_LONG, InputPolicy com resposta única sobre o laço de redirects reusando as peças do redirect.rs), variante InputTooLong no modelo de erros, flag --input ligada na CLI com saída 12, asserção assert_input_required na suíte de contrato e docs atualizados; teste do #4 com a premissa expirada reescrito (ref #6 - ph5)
- adaptador Gemini de leitura (TLS, status 20/30/40/50/60) (closes #5 - ph9)
- adaptador Gemini de leitura: rustls 0.23 sem CA (pré-TOFU do #7), URL crua + CRLF, tabela de status da spec §6 com ERR_INPUT_REQUIRED pro 10/11, redirect relativo resolvido no adaptador, corpo em fluxo via BodyStream::from_iter e registro no binário (ref #5 - ph5)
- CLI mínima sobre a porta (flags da spec, -o, -i, códigos ERR_*) (closes #4 - ph9)
- CLI mínima: parsing no modelo do curl, montagem do pedido com recusa ERR_UNSUPPORTED_METHOD, execução sobre o registro com redirects e códigos de saída por classe de erro (ref #4 - ph5)
- núcleo puro, porta de protocolo e registro de esquemas (closes #3 - ph9)
- núcleo puro, porta de protocolo, registro de esquemas, redirects, fake e suíte de contrato (ref #3 - ph5)

### Refactoring
- **gemini:** slot TOFU com leitura única do desfecho: slot_cert_changed e slot_failure viram slot_error só, consumido pelo connect (erro de handshake) e pelo persist_decision (pós-handshake), sem mudança de comportamento — suíte verde e clippy limpo (ref #7 - ph6)
- laço de sessão único em redirect::drive: RedirectPolicy::follow e InputPolicy::follow delegam ao mesmo laço (redirects até o teto e, com valor, a resposta única ao ERR_INPUT_REQUIRED), sem mudança de comportamento — 196/196 verdes, fmt e clippy limpos (ref #6 - ph6)
- correção da refatoração: chave excedente do fechamento antigo removida, suíte de volta a 129/129 (ref #5 - ph6)
- tabela de status extraída do fetch pra respond, escrita do pedido pra write_request e split_authority_path enxuto, sem mudança de comportamento (ref #5 - ph6)
- bombeamento do corpo e diagnóstico de erro do núcleo extraídos do execute, sem mudança de comportamento (ref #4 - ph6)
- busca de header compartilhada e montagem do próximo pedido extraída no redirect (ref #3 - ph6)

### Documentation
- **gemini:** desenho da confiança TLS por TOFU em docs/dev/tofu.md: store XDG em known_hosts (host:porta + SHA-256 do DER), decisão pura (pina após handshake bom, divergência recusa, aceite pontual atualiza), slot entre verificador e connect com handshake ansioso, flag --accept-cert e saída 13 pro ERR_CERT_CHANGED (ref #7 - ph3)
- desenho do status 10/11 via --input em docs/dev/input.md: política de input do núcleo (InputPolicy sobre o laço de redirects), percent-encoding RFC 3986 estrito, teto de 1024 bytes com ERR_INPUT_TOO_LONG, resposta única na URL corrente e sigilo do valor do 11 provado por teste (ref #6 - ph3)
- desenho do adaptador Gemini em docs/dev/gemini.md: rustls sem CA (pré-TOFU do #7), tabela de status da spec §6, ERR_INPUT_REQUIRED pro 10/11, redirect relativo resolvido no adaptador e corpo em fluxo com BodyStream::from_iter (ref #5 - ph3)
- desenho da CLI mínima em docs/dev/cli.md: parsing no modelo do curl, recusa explícita de método, códigos de saída por classe de erro (ref #4 - ph3)
- desenho do núcleo puro e da porta de protocolo em docs/dev/nucleo-e-porta.md (ref #3 - ph3)
- Documentação permanente inicial: spec da V1 e ADRs em docs/ (closes #2 - ph9)
- spec da V1 e ADRs 0001-0004 em docs/dev (ref #2 - ph3)

### Testing
- mutação do diff (cargo-mutants 27.1.0 direto, TMPDIR fora do tmpfs; cccp mutate defeituoso, cccp#238/#244/#250): a baseline da rodada 1 expôs corrida real — testes dos tickets #5/#6 usavam GeminiPort::new() e piniam na store XDG compartilhada, e porta efêmera reusada herdava pin de outro servidor (CertChanged espúrio); correção: porta_isolada() e XDG isolado por teste nas suítes de bancada, store real limpa dos pins de bancada e timeout de leitura da bancada de 1 s pra 10 s (handshake sob carga era derrubado). Rodada 1 do diff: 60 mutantes, 49 mortos, 8 inviáveis, 3 escapados (braço Failed do slot_error, guarda NotFound do Store::load, is_empty); correções: provas da store malformada ponta a ponta, load em diretório e store não-vazia. Rodadas finais por arquivo: tofu.rs 38 mutantes, 36 mortos, 2 inviáveis, 0 escapados (o && de valid_fingerprint escapou na primeira final e ganhou provas dos dois lados); gemini.rs parcial interrompida por SIGTERM da VM com 0 escapados em 34 e o braço Failed morto; consolidado do diff: 0 escapados, 0 timeouts (ref #7 - ph7)
- suíte da TOFU: funções puras (digital SHA-256, parsing/serialização da store, caminho XDG, tabela de decisão), bancada TLS com rotação de certificado no mesmo host:porta e provas ponta a ponta (pina, casa, troca com ERR_CERT_CHANGED e store intacta, aceite pontual atualiza, entrada removida, handshake quebrado não pina, binário com saída 13), CLI da flag --accept-cert (vermelho: módulo tofu inexistente) (ref #7 - ph4)
- mutação do diff (cargo-mutants 27.1.0 direto, TMPDIR fora do tmpfs; cccp mutate defeituoso, cccp#238/#244/#250): rodada 1 com 34 mutantes, 1 escapado (assert_input_required substituída por () sem meta-teste) e 1 timeout (+= virando *= no contador do laço); correções: meta-testes should_panic da asserção de contrato (fake e bancada), drive reestruturado em for sobre degraus com fetch_maybe_answered (sem aritmética de contador) e testes da resposta com teto zero; rodada final nos arquivos corrigidos: 7 mutantes, 0 escapados, 0 timeouts; consolidado do diff: 0 escapados, 0 timeouts (ref #6 - ph7)
- suíte do status 10/11 via --input: funções puras (codificação e teto de 1024), política contra porta de bancada (resposta única, redirect antes/depois, tetos), ponta a ponta na bancada TLS com prova de sigilo do 11, CLI (parsing, códigos 0/11/12) e casos 10/11 na suíte de contrato (vermelho: módulo input inexistente) (ref #6 - ph4)
- mutação do diff: rodada 1 com 72 mutantes, 8 escapados e 6 timeouts — helpers puros do adaptador públicos e testados direto (autoridade, porta, linha de status, resolução), teto exato da linha de status, corpo corrompido no meio do fluxo e pedaço de 16 KiB observável; rodada final: 72 mutantes, 62 mortos, 10 inviáveis, 0 escapados, 0 timeouts (cargo-mutants direto sobre o diff, TMPDIR fora do tmpfs; cccp mutate segue defeituoso, cccp#238/#244/#250) (ref #5 - ph7)
- suíte do adaptador Gemini: bancada TLS hermética (rustls+rcgen), contrato do #3 contra o adaptador, classes de status da spec §6, redirect relativo e recusas (vermelho: módulo gemini inexistente) (ref #5 - ph4)
- mutação rodada 1: 99 mutantes, 7 escapados e 11 timeouts — parsing reescrito sobre iterador (sem aritmética de índices), redundância de -h/--help/--version removida e testes pros métodos PUT/DELETE e pro hífen posicional (ref #4 - ph7)
- suíte da CLI: parsing no modelo do curl, execução contra o fake, recusa de método e binário ponta a ponta (vermelho: módulo cli inexistente) (ref #4 - ph4)
- mutação do diff: 70 mutantes, 0 escapados — meta-testes do contrato, next_chunk, fatiamento observável e laço limitado (ref #3 - ph7)
- suíte do núcleo e da porta: tipos, registro, contrato contra o fake e redirects (ref #3 - ph4)

### Maintenance
- higiene da fase 8: fmt --check e clippy -D warnings verdes (cccp hygiene); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime (core.hooksPath=/dev/null), verde no CI (ref #7 - ph8)
- **gemini:** status 10/11 via --input' (#19) from feat/6-status-10-11-via-input into main
- higiene da fase 8: fmt --check e clippy -D warnings verdes (cccp hygiene); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime (core.hooksPath=/dev/null), verde no CI (ref #6 - ph8)
- **gemini:** adaptador Gemini — leitura (20, 30/31, 40/50, 60)' (#18) from feat/5-adaptador-gemini-leitura-20-30-31-40-50-60 into main
- higiene da fase 8: fmt e clippy -D warnings verdes; BodyStream::from_iter renomeado pra from_iterator (clippy::should_implement_trait); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime, verde no CI (ref #5 - ph8)
- CLI mínima sobre a porta (flags da spec, -o, -i, códigos ERR_*)' (#17) from feat/4-cli-minima-sobre-a-porta-flags-da-spec-o-i-co into main
- higiene da fase 8: fmt, clippy -D warnings e check (34/35 local; KOLLONTAI-018 é artefato do runtime, verde no CI) (ref #4 - ph8)
- núcleo puro, porta de protocolo e registro de esquemas' (#16) from feat/3-nucleo-puro-porta-de-protocolo-e-registro-de-esquemas into main
- higiene da fase 8: fmt, clippy -D warnings e check (ref #3 - ph8)
- documentação permanente inicial — spec da V1 e ADRs 0001–0004 em docs/' (#14) from docs/2-documentacao-permanente-inicial-spec-da-v1-e-adrs-0001-0004-em-docs into main
- atualiza branch do #2 com a main pos-#13 (banner + workflow GitHub) (ref #2)
- **init:** Dia Zero — anatomia do repo (GOST), LICENSE GPL-3.0, README, CI, .gost/' (#13) from chore/1-dia-zero-anatomia-do-repo-gost-license-gpl-3-0-readme-ci-gost into main
- workflow de checks no GitHub (modelo canônico) (ref #2)
- workflow de checks no GitHub (modelo canônico) (ref #1)
- Dia Zero do Caracol: anatomia GOST completa e auditada (closes #1 - ph9)
- lockfile inicial do workspace (ref #1)
- **site:** banner institucional do projeto (ref #1)
- anatomia inicial do repo (Dia Zero) (ref #1)

## [0.2.0] - 2026-12-28

### Features
- status 10/11 respondido via --input: módulo input do núcleo (percent-encoding RFC 3986 estrito, URL respondida com teto de 1024 e ERR_INPUT_TOO_LONG, InputPolicy com resposta única sobre o laço de redirects reusando as peças do redirect.rs), variante InputTooLong no modelo de erros, flag --input ligada na CLI com saída 12, asserção assert_input_required na suíte de contrato e docs atualizados; teste do #4 com a premissa expirada reescrito (ref #6 - ph5)
- adaptador Gemini de leitura (TLS, status 20/30/40/50/60) (closes #5 - ph9)
- adaptador Gemini de leitura: rustls 0.23 sem CA (pré-TOFU do #7), URL crua + CRLF, tabela de status da spec §6 com ERR_INPUT_REQUIRED pro 10/11, redirect relativo resolvido no adaptador, corpo em fluxo via BodyStream::from_iter e registro no binário (ref #5 - ph5)
- CLI mínima sobre a porta (flags da spec, -o, -i, códigos ERR_*) (closes #4 - ph9)
- CLI mínima: parsing no modelo do curl, montagem do pedido com recusa ERR_UNSUPPORTED_METHOD, execução sobre o registro com redirects e códigos de saída por classe de erro (ref #4 - ph5)
- núcleo puro, porta de protocolo e registro de esquemas (closes #3 - ph9)
- núcleo puro, porta de protocolo, registro de esquemas, redirects, fake e suíte de contrato (ref #3 - ph5)

### Refactoring
- laço de sessão único em redirect::drive: RedirectPolicy::follow e InputPolicy::follow delegam ao mesmo laço (redirects até o teto e, com valor, a resposta única ao ERR_INPUT_REQUIRED), sem mudança de comportamento — 196/196 verdes, fmt e clippy limpos (ref #6 - ph6)
- correção da refatoração: chave excedente do fechamento antigo removida, suíte de volta a 129/129 (ref #5 - ph6)
- tabela de status extraída do fetch pra respond, escrita do pedido pra write_request e split_authority_path enxuto, sem mudança de comportamento (ref #5 - ph6)
- bombeamento do corpo e diagnóstico de erro do núcleo extraídos do execute, sem mudança de comportamento (ref #4 - ph6)
- busca de header compartilhada e montagem do próximo pedido extraída no redirect (ref #3 - ph6)

### Documentation
- desenho do status 10/11 via --input em docs/dev/input.md: política de input do núcleo (InputPolicy sobre o laço de redirects), percent-encoding RFC 3986 estrito, teto de 1024 bytes com ERR_INPUT_TOO_LONG, resposta única na URL corrente e sigilo do valor do 11 provado por teste (ref #6 - ph3)
- desenho do adaptador Gemini em docs/dev/gemini.md: rustls sem CA (pré-TOFU do #7), tabela de status da spec §6, ERR_INPUT_REQUIRED pro 10/11, redirect relativo resolvido no adaptador e corpo em fluxo com BodyStream::from_iter (ref #5 - ph3)
- desenho da CLI mínima em docs/dev/cli.md: parsing no modelo do curl, recusa explícita de método, códigos de saída por classe de erro (ref #4 - ph3)
- desenho do núcleo puro e da porta de protocolo em docs/dev/nucleo-e-porta.md (ref #3 - ph3)
- Documentação permanente inicial: spec da V1 e ADRs em docs/ (closes #2 - ph9)
- spec da V1 e ADRs 0001-0004 em docs/dev (ref #2 - ph3)

### Testing
- mutação do diff (cargo-mutants 27.1.0 direto, TMPDIR fora do tmpfs; cccp mutate defeituoso, cccp#238/#244/#250): rodada 1 com 34 mutantes, 1 escapado (assert_input_required substituída por () sem meta-teste) e 1 timeout (+= virando *= no contador do laço); correções: meta-testes should_panic da asserção de contrato (fake e bancada), drive reestruturado em for sobre degraus com fetch_maybe_answered (sem aritmética de contador) e testes da resposta com teto zero; rodada final nos arquivos corrigidos: 7 mutantes, 0 escapados, 0 timeouts; consolidado do diff: 0 escapados, 0 timeouts (ref #6 - ph7)
- suíte do status 10/11 via --input: funções puras (codificação e teto de 1024), política contra porta de bancada (resposta única, redirect antes/depois, tetos), ponta a ponta na bancada TLS com prova de sigilo do 11, CLI (parsing, códigos 0/11/12) e casos 10/11 na suíte de contrato (vermelho: módulo input inexistente) (ref #6 - ph4)
- mutação do diff: rodada 1 com 72 mutantes, 8 escapados e 6 timeouts — helpers puros do adaptador públicos e testados direto (autoridade, porta, linha de status, resolução), teto exato da linha de status, corpo corrompido no meio do fluxo e pedaço de 16 KiB observável; rodada final: 72 mutantes, 62 mortos, 10 inviáveis, 0 escapados, 0 timeouts (cargo-mutants direto sobre o diff, TMPDIR fora do tmpfs; cccp mutate segue defeituoso, cccp#238/#244/#250) (ref #5 - ph7)
- suíte do adaptador Gemini: bancada TLS hermética (rustls+rcgen), contrato do #3 contra o adaptador, classes de status da spec §6, redirect relativo e recusas (vermelho: módulo gemini inexistente) (ref #5 - ph4)
- mutação rodada 1: 99 mutantes, 7 escapados e 11 timeouts — parsing reescrito sobre iterador (sem aritmética de índices), redundância de -h/--help/--version removida e testes pros métodos PUT/DELETE e pro hífen posicional (ref #4 - ph7)
- suíte da CLI: parsing no modelo do curl, execução contra o fake, recusa de método e binário ponta a ponta (vermelho: módulo cli inexistente) (ref #4 - ph4)
- mutação do diff: 70 mutantes, 0 escapados — meta-testes do contrato, next_chunk, fatiamento observável e laço limitado (ref #3 - ph7)
- suíte do núcleo e da porta: tipos, registro, contrato contra o fake e redirects (ref #3 - ph4)

### Maintenance
- higiene da fase 8: fmt --check e clippy -D warnings verdes (cccp hygiene); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime (core.hooksPath=/dev/null), verde no CI (ref #6 - ph8)
- **gemini:** adaptador Gemini — leitura (20, 30/31, 40/50, 60)' (#18) from feat/5-adaptador-gemini-leitura-20-30-31-40-50-60 into main
- higiene da fase 8: fmt e clippy -D warnings verdes; BodyStream::from_iter renomeado pra from_iterator (clippy::should_implement_trait); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime, verde no CI (ref #5 - ph8)
- CLI mínima sobre a porta (flags da spec, -o, -i, códigos ERR_*)' (#17) from feat/4-cli-minima-sobre-a-porta-flags-da-spec-o-i-co into main
- higiene da fase 8: fmt, clippy -D warnings e check (34/35 local; KOLLONTAI-018 é artefato do runtime, verde no CI) (ref #4 - ph8)
- núcleo puro, porta de protocolo e registro de esquemas' (#16) from feat/3-nucleo-puro-porta-de-protocolo-e-registro-de-esquemas into main
- higiene da fase 8: fmt, clippy -D warnings e check (ref #3 - ph8)
- documentação permanente inicial — spec da V1 e ADRs 0001–0004 em docs/' (#14) from docs/2-documentacao-permanente-inicial-spec-da-v1-e-adrs-0001-0004-em-docs into main
- atualiza branch do #2 com a main pos-#13 (banner + workflow GitHub) (ref #2)
- **init:** Dia Zero — anatomia do repo (GOST), LICENSE GPL-3.0, README, CI, .gost/' (#13) from chore/1-dia-zero-anatomia-do-repo-gost-license-gpl-3-0-readme-ci-gost into main
- workflow de checks no GitHub (modelo canônico) (ref #2)
- workflow de checks no GitHub (modelo canônico) (ref #1)
- Dia Zero do Caracol: anatomia GOST completa e auditada (closes #1 - ph9)
- lockfile inicial do workspace (ref #1)
- **site:** banner institucional do projeto (ref #1)
- anatomia inicial do repo (Dia Zero) (ref #1)

## [0.2.0] - 2026-12-27

### Features
- adaptador Gemini de leitura: rustls 0.23 sem CA (pré-TOFU do #7), URL crua + CRLF, tabela de status da spec §6 com ERR_INPUT_REQUIRED pro 10/11, redirect relativo resolvido no adaptador, corpo em fluxo via BodyStream::from_iter e registro no binário (ref #5 - ph5)
- CLI mínima sobre a porta (flags da spec, -o, -i, códigos ERR_*) (closes #4 - ph9)
- CLI mínima: parsing no modelo do curl, montagem do pedido com recusa ERR_UNSUPPORTED_METHOD, execução sobre o registro com redirects e códigos de saída por classe de erro (ref #4 - ph5)
- núcleo puro, porta de protocolo e registro de esquemas (closes #3 - ph9)
- núcleo puro, porta de protocolo, registro de esquemas, redirects, fake e suíte de contrato (ref #3 - ph5)

### Refactoring
- correção da refatoração: chave excedente do fechamento antigo removida, suíte de volta a 129/129 (ref #5 - ph6)
- tabela de status extraída do fetch pra respond, escrita do pedido pra write_request e split_authority_path enxuto, sem mudança de comportamento (ref #5 - ph6)
- bombeamento do corpo e diagnóstico de erro do núcleo extraídos do execute, sem mudança de comportamento (ref #4 - ph6)
- busca de header compartilhada e montagem do próximo pedido extraída no redirect (ref #3 - ph6)

### Documentation
- desenho do adaptador Gemini em docs/dev/gemini.md: rustls sem CA (pré-TOFU do #7), tabela de status da spec §6, ERR_INPUT_REQUIRED pro 10/11, redirect relativo resolvido no adaptador e corpo em fluxo com BodyStream::from_iter (ref #5 - ph3)
- desenho da CLI mínima em docs/dev/cli.md: parsing no modelo do curl, recusa explícita de método, códigos de saída por classe de erro (ref #4 - ph3)
- desenho do núcleo puro e da porta de protocolo em docs/dev/nucleo-e-porta.md (ref #3 - ph3)
- Documentação permanente inicial: spec da V1 e ADRs em docs/ (closes #2 - ph9)
- spec da V1 e ADRs 0001-0004 em docs/dev (ref #2 - ph3)

### Testing
- mutação do diff: rodada 1 com 72 mutantes, 8 escapados e 6 timeouts — helpers puros do adaptador públicos e testados direto (autoridade, porta, linha de status, resolução), teto exato da linha de status, corpo corrompido no meio do fluxo e pedaço de 16 KiB observável; rodada final: 72 mutantes, 62 mortos, 10 inviáveis, 0 escapados, 0 timeouts (cargo-mutants direto sobre o diff, TMPDIR fora do tmpfs; cccp mutate segue defeituoso, cccp#238/#244/#250) (ref #5 - ph7)
- suíte do adaptador Gemini: bancada TLS hermética (rustls+rcgen), contrato do #3 contra o adaptador, classes de status da spec §6, redirect relativo e recusas (vermelho: módulo gemini inexistente) (ref #5 - ph4)
- mutação rodada 1: 99 mutantes, 7 escapados e 11 timeouts — parsing reescrito sobre iterador (sem aritmética de índices), redundância de -h/--help/--version removida e testes pros métodos PUT/DELETE e pro hífen posicional (ref #4 - ph7)
- suíte da CLI: parsing no modelo do curl, execução contra o fake, recusa de método e binário ponta a ponta (vermelho: módulo cli inexistente) (ref #4 - ph4)
- mutação do diff: 70 mutantes, 0 escapados — meta-testes do contrato, next_chunk, fatiamento observável e laço limitado (ref #3 - ph7)
- suíte do núcleo e da porta: tipos, registro, contrato contra o fake e redirects (ref #3 - ph4)

### Maintenance
- higiene da fase 8: fmt e clippy -D warnings verdes; BodyStream::from_iter renomeado pra from_iterator (clippy::should_implement_trait); check --strict 34/35 local, único FAIL é o KOLLONTAI-018, artefato do runtime, verde no CI (ref #5 - ph8)
- CLI mínima sobre a porta (flags da spec, -o, -i, códigos ERR_*)' (#17) from feat/4-cli-minima-sobre-a-porta-flags-da-spec-o-i-co into main
- higiene da fase 8: fmt, clippy -D warnings e check (34/35 local; KOLLONTAI-018 é artefato do runtime, verde no CI) (ref #4 - ph8)
- núcleo puro, porta de protocolo e registro de esquemas' (#16) from feat/3-nucleo-puro-porta-de-protocolo-e-registro-de-esquemas into main
- higiene da fase 8: fmt, clippy -D warnings e check (ref #3 - ph8)
- documentação permanente inicial — spec da V1 e ADRs 0001–0004 em docs/' (#14) from docs/2-documentacao-permanente-inicial-spec-da-v1-e-adrs-0001-0004-em-docs into main
- atualiza branch do #2 com a main pos-#13 (banner + workflow GitHub) (ref #2)
- **init:** Dia Zero — anatomia do repo (GOST), LICENSE GPL-3.0, README, CI, .gost/' (#13) from chore/1-dia-zero-anatomia-do-repo-gost-license-gpl-3-0-readme-ci-gost into main
- workflow de checks no GitHub (modelo canônico) (ref #2)
- workflow de checks no GitHub (modelo canônico) (ref #1)
- Dia Zero do Caracol: anatomia GOST completa e auditada (closes #1 - ph9)
- lockfile inicial do workspace (ref #1)
- **site:** banner institucional do projeto (ref #1)
- anatomia inicial do repo (Dia Zero) (ref #1)

## [0.2.0] - 2026-12-27

### Features
- CLI mínima: parsing no modelo do curl, montagem do pedido com recusa ERR_UNSUPPORTED_METHOD, execução sobre o registro com redirects e códigos de saída por classe de erro (ref #4 - ph5)
- núcleo puro, porta de protocolo e registro de esquemas (closes #3 - ph9)
- núcleo puro, porta de protocolo, registro de esquemas, redirects, fake e suíte de contrato (ref #3 - ph5)

### Refactoring
- bombeamento do corpo e diagnóstico de erro do núcleo extraídos do execute, sem mudança de comportamento (ref #4 - ph6)
- busca de header compartilhada e montagem do próximo pedido extraída no redirect (ref #3 - ph6)

### Documentation
- desenho da CLI mínima em docs/dev/cli.md: parsing no modelo do curl, recusa explícita de método, códigos de saída por classe de erro (ref #4 - ph3)
- desenho do núcleo puro e da porta de protocolo em docs/dev/nucleo-e-porta.md (ref #3 - ph3)
- Documentação permanente inicial: spec da V1 e ADRs em docs/ (closes #2 - ph9)
- spec da V1 e ADRs 0001-0004 em docs/dev (ref #2 - ph3)

### Testing
- mutação rodada 1: 99 mutantes, 7 escapados e 11 timeouts — parsing reescrito sobre iterador (sem aritmética de índices), redundância de -h/--help/--version removida e testes pros métodos PUT/DELETE e pro hífen posicional (ref #4 - ph7)
- suíte da CLI: parsing no modelo do curl, execução contra o fake, recusa de método e binário ponta a ponta (vermelho: módulo cli inexistente) (ref #4 - ph4)
- mutação do diff: 70 mutantes, 0 escapados — meta-testes do contrato, next_chunk, fatiamento observável e laço limitado (ref #3 - ph7)
- suíte do núcleo e da porta: tipos, registro, contrato contra o fake e redirects (ref #3 - ph4)

### Maintenance
- higiene da fase 8: fmt, clippy -D warnings e check (34/35 local; KOLLONTAI-018 é artefato do runtime, verde no CI) (ref #4 - ph8)
- núcleo puro, porta de protocolo e registro de esquemas' (#16) from feat/3-nucleo-puro-porta-de-protocolo-e-registro-de-esquemas into main
- higiene da fase 8: fmt, clippy -D warnings e check (ref #3 - ph8)
- documentação permanente inicial — spec da V1 e ADRs 0001–0004 em docs/' (#14) from docs/2-documentacao-permanente-inicial-spec-da-v1-e-adrs-0001-0004-em-docs into main
- atualiza branch do #2 com a main pos-#13 (banner + workflow GitHub) (ref #2)
- **init:** Dia Zero — anatomia do repo (GOST), LICENSE GPL-3.0, README, CI, .gost/' (#13) from chore/1-dia-zero-anatomia-do-repo-gost-license-gpl-3-0-readme-ci-gost into main
- workflow de checks no GitHub (modelo canônico) (ref #2)
- workflow de checks no GitHub (modelo canônico) (ref #1)
- Dia Zero do Caracol: anatomia GOST completa e auditada (closes #1 - ph9)
- lockfile inicial do workspace (ref #1)
- **site:** banner institucional do projeto (ref #1)
- anatomia inicial do repo (Dia Zero) (ref #1)

## [0.2.0] - 2026-12-27

### Features
- núcleo puro, porta de protocolo, registro de esquemas, redirects, fake e suíte de contrato (ref #3 - ph5)

### Refactoring
- busca de header compartilhada e montagem do próximo pedido extraída no redirect (ref #3 - ph6)

### Documentation
- desenho do núcleo puro e da porta de protocolo em docs/dev/nucleo-e-porta.md (ref #3 - ph3)
- Documentação permanente inicial: spec da V1 e ADRs em docs/ (closes #2 - ph9)
- spec da V1 e ADRs 0001-0004 em docs/dev (ref #2 - ph3)

### Testing
- mutação do diff: 70 mutantes, 0 escapados — meta-testes do contrato, next_chunk, fatiamento observável e laço limitado (ref #3 - ph7)
- suíte do núcleo e da porta: tipos, registro, contrato contra o fake e redirects (ref #3 - ph4)

### Maintenance
- higiene da fase 8: fmt, clippy -D warnings e check (ref #3 - ph8)
- documentação permanente inicial — spec da V1 e ADRs 0001–0004 em docs/' (#14) from docs/2-documentacao-permanente-inicial-spec-da-v1-e-adrs-0001-0004-em-docs into main
- atualiza branch do #2 com a main pos-#13 (banner + workflow GitHub) (ref #2)
- **init:** Dia Zero — anatomia do repo (GOST), LICENSE GPL-3.0, README, CI, .gost/' (#13) from chore/1-dia-zero-anatomia-do-repo-gost-license-gpl-3-0-readme-ci-gost into main
- workflow de checks no GitHub (modelo canônico) (ref #2)
- workflow de checks no GitHub (modelo canônico) (ref #1)
- Dia Zero do Caracol: anatomia GOST completa e auditada (closes #1 - ph9)
- lockfile inicial do workspace (ref #1)
- **site:** banner institucional do projeto (ref #1)
- anatomia inicial do repo (Dia Zero) (ref #1)

## [0.1.1] - 2026-12-27

### Documentation
- spec da V1 e ADRs 0001-0004 em docs/dev (ref #2 - ph3)

### Maintenance
- lockfile inicial do workspace (ref #1)
- **site:** banner institucional do projeto (ref #1)
- anatomia inicial do repo (Dia Zero) (ref #1)

## [Unreleased]

### Added
- Inicialização do repositório em conformidade com a norma GOST v3.
