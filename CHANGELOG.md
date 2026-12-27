# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
