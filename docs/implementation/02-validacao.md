# Critérios de validação

## 1. Princípios

1. **Verdade mínima.** Manifesto, contrato e teste são a verdade; índice, golden e superfície são
   derivados com hash.
2. **Gate local.** `./tools/verify.sh` (sem `--strict`) é o sinal disponível: falhas acumuladas e `not_run` com dono. `--strict` encerra `false` por desenho e não é selo de pronto; teste verde fora dele é informação.
3. **Falha antes do erro.** O invariante existe como teste nomeado antes da implementação que o
   poderia violar.
4. **Erro que ensina.** Todo erro tem `code`, `message`, `reproduce` e opções válidas quando a
   operação é desconhecida; `hint` nunca repete valor sensível.
5. **Proveniência.** Toda medição publica instrumento, `git_sha`, versões pinadas e população.
6. **Remoção.** Gate ou mecanismo que não muda diff, erro ou custo quando desligado é removido.

## 2. Comandos por fase

| Fase | Comando de saída | Critério |
|---|---|---|
| P0 | `cargo check -p router-auy`; `read_first` ≤ 5 arquivos | verde; `ctx` `not_run` |
| P1 | `cargo nextest run -E 'package(router-auy)'`; `cargo test -p router-auy --test trybuild` | tipos e selo |
| P2 | `cargo nextest run -E 'package(router-auy)' -- dispatch.` | registry fechado |
| P3 | `cargo test -p router-auy --test trybuild` | sete compile-fail |
| P4 | `cargo nextest run -E 'package(router-auy)' -- cache.` | contador zero |
| P5 | `cargo nextest run -E 'package(router-auy)' -- headers.`; `./tools/verify.sh --strict` | golden `not_run` (dono `auy-router`) |
| P6 | `cargo nextest run -E 'package(router-auy)' -- csrf.`; `-- boot.`; `-- proxy.` | ordem e boot |
| P7 | `cargo nextest run -E 'package(router-auy)' -- mcp.`; `-- agent.`; `-- projection.parity` | projeções |
| P8 | `./tools/verify.sh` (sem `--strict`) | `not_run` nomeado; `--strict` `false` por desenho |
| P9 | medição local | `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`) |
| P10 | comando do `fire-test` (README) + prova no browser | paridade observável |

## 3. Matriz de conformidade

Cada obrigação de [`../design/08-adaptador-e-conformidade.md`](../design/08-adaptador-e-conformidade.md)
§1 tem prova nomeada. A matriz é a ponte entre a tese e o código.

| Obrigação | Testes | Fase |
|---|---|---|
| Contrato nomeia a operação | `dispatch.unknown_operation_fails_loud`, `route_conflict_names_opponent` | P2 |
| Registro fechado | `duplicate_operation_rejected`, `mcp.tool_outside_registry` | P2, P7 |
| Adaptador valida | `ui.path_string_rejected`, `boundary.input_before_use_case`, `csrf.before_effect` | P3, P6 |
| Destino autoriza por requisição | `auth.order_does_not_grant`, `mcp.session_not_authority`, `ip.not_authority` | P6, P7 |
| Linguagem é dado | `dispatch.unknown_operation_fails_loud`, `dispatch.fail_loud` | P2 |
| Ferramenta mínima e efeito nomeado | `hitl.agent_cannot_self_confirm`, `hitl.resume_no_duplicate_effect` | P7 |
| Orçamento declarado | `budget.exceeded_before_effect`, `agent.sse_budget_closes` | P6, P7 |
| Erro que ensina | `errors.structured`, `dispatch.fail_loud` | P2 |
| Default seguro | `boot.rejects_unsafe_manifest`, `headers.canonical_order`, `cookie.scoped_by_root` | P5, P6 |
| Proveniência do servido | `assets.unknown_key_404`, golden `not_run` (dono `auy-router`) | P5, P8 |
| Redação antes da projeção | `secrets.absent` + teste de remoção | P8 |
| Uma operação, N projeções | `projection.parity` | P7 |

## 4. Orçamentos

| Recurso | Limite | Fonte |
|---|---|---|
| `read_first` | ≤ 5 arquivos | `MODULE.md` |
| `ctx --brief` | `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`) | tese |
| Tempo de `ctx` | < 1 s | tese |
| `verify --strict` | < 60 s | tese |
| Costuras | ≤ 3 | tese |
| Operações | ≤ 8 | `MODULE.md` |
| Execuções de `verify` | duas, mesmo `golden_sha256` | tese |

## 5. Ledger canônico de ADRs

Os IDs `ADR-router-*` aparecem com significados diferentes em `00` §4, `03` §7 e `04` §5 (achado
R9). O ledger canônico passa a ser `ADR-route-NNN`, abaixo. Um ID antigo ou mapeia para um destes ou
é fechado como "decorrência de invariante, sem ADR".

| ID | Decisão | Origem |
|---|---|---|
| `ADR-route-001` | Porta de autorização no contrato; `auth-auy` no root | R1, D-A1 |
| `ADR-route-002` | Dono da projeção de headers: router projeta, `html-auy` fornece nonce | R5, D-A2 |
| `ADR-route-003` | Conjunto canônico de headers e entrada de um novo | D-A3 |
| `ADR-route-004` | Prefixo de cookie (`__Host-` vs `__Http-`/`__Host-Http-`) | D-A4 |
| `ADR-route-005` | Validador de representação SSR (versão declarada) | R8, D-A5 |
| `ADR-route-006` | Cadeia de proxy confiável e formato (`Forwarded`/XFF) | D-A6 |
| `ADR-route-007` | Rate limit fail-open ou fail-closed | D-A7 |
| `ADR-route-008` | Mecanismo de CSRF (double-submit assinado vs synchronizer) | R2 |
| `ADR-route-009` | Forma do módulo e `read_first` (≤ 5 arquivos reais) | R7 |
| `ADR-route-010` | Ledger de efeito, confirmação e idempotência | 04 N12 |
| `ADR-route-011` | Versão de protocolo MCP/AG-UI fixada no adaptador | 04 |
| `ADR-route-012` | Fronteira do manifesto de assets e cache do manifesto | 04 N5 |
| `ADR-route-013` | Exposição de origem das projeções de IA (`exposedTo`/`fromOrigins`) | 04 |
| `ADR-route-014` | Orçamento de SSE e backpressure | 04 N11 |

Toda ADR entra no mesmo diff da mudança. Afrouxar default seguro exige dono, população afetada e
página ligada ao diff.

## 6. Protocolo de teste de remoção

Para cada gate, header, projeção ou validação nova:

1. Rodar a suíte com o item ligado e registrar diff, erro e custo.
2. Desligar só o item.
3. Se nada muda em diff, erro ou custo, remover o item.
4. Se muda, registrar o sinal observado e manter com teste nomeado.

O protocolo vale para gates e para mecanismos: o `08` §3 aplica o mesmo teste ao router inteiro.

## 7. Protocolo de medição

- Mesmo runner, mesmo commit, mesmas versões, mesmo payload, warmup declarado.
- Múltiplas execuções; publicar p50/p95/p99, erro, CPU, RSS e alocações.
- Baseline `axum` equivalente e router no mesmo processo de medição.
- Nunca citar número de upstream como resultado próprio.
- `medicoes.jsonl` não mede tokens nem decisões corretas; não usar como prova do agente.

## 8. Evidência

Formato mínimo por fase concluída:

```text
fase: P6
comando: cargo nextest run -E 'package(router-auy)' -- csrf.
resultado: 7 passed, 0 failed
commit: <git_sha>
golden_sha256: <hash>
```

Sem comando, commit e resultado, a fase está aberta.

## 9. Definição de pronto global

- [ ] `./tools/verify.sh` (sem `--strict`): falhas acumuladas e `not_run` com dono; `--strict` não é selo.
- [ ] `read_first` ≤ 5 arquivos; `ctx` `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`).
- [ ] Cada invariante de `MODULE.md` tem teste nomeado e evidência.
- [ ] Nenhuma ferramenta aberta no registro de funções.
- [ ] `secrets.absent` verde com teste de remoção.
- [ ] Golden `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`); nenhum derivado editado à mão.
- [ ] Nenhuma dependência proibida no contrato.
- [ ] Projeções de IA com paridade provada.
- [ ] `fire-test` integrado com paridade e achados fechados.
- [ ] Medições com instrumento, runner, commit e população.

## 10. Gates ausentes

| Gate | Estado | Dono | Próximo comando |
|---|---|---|---|
| módulo (`verify module=route --strict`) | `not_run` | `auy-router` | `./tools/verify.sh --strict` |
| golden/sidecar (`auy gen --check`) | `not_run` | `auy-router` | `./tools/verify.sh --strict` |
| CLI (`ctx`, `auy verify`) | `not_run` | `auy-router` | `./tools/verify.sh --strict` |
