# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
