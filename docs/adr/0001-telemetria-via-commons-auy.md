# 0001 — Telemetria via `commons_auy`

**Status:** aceita e aplicada em `router-auy` `0.1.0`.

## Gatilho

O roteador precisa medir decisões de rota, validação de política e efeitos sem virar dono de
subscriber, formato de campo nem relógio global. Duas costuras locais duplicariam a política de
redação já existente e abririam espaço para captura de argumentos de requisição.

## Pedido

Instrumentar funções públicas e caminhos internos com `auy_trace!` / `auy_trace_result!` de
`commons_auy`, em target `route`, com `phase=enter|exit` e `elapsed_ns` em `DEBUG`. O relógio vem
da costura `commons_auy::telemetry::Clock::now_ns`, injetada nos testes por `set_clock`; a
biblioteca não instala subscriber e não lê nem aloca campo quando `DEBUG` está desligado.

## População afetada

Consumidores do adaptador, operadores que coletam spans e quem mantém o orçamento de latência.
Nenhum dado de request entra no span; o consumidor escolhe o subscriber no composition root.

## Oráculo

**Derivado** da política de telemetria do projeto: campos em allowlist, redação fail-closed e
`elapsed_ns` de relógio injetado (`project-guidelines/checklists/crate-ready.md`). A razão é que
instrumentação não pode alterar a decisão de rota nem vazar dado do chamador.

## Contraexemplo

Um span `INFO` com `user_id` no adaptador, `elapsed_ns` lido de `Instant::now()` direto no
roteador, ou `#[instrument]` sem `skip_all` que capture `Parts` da requisição: qualquer um deles
deve falhar em revisão e nos gates de instrumentação.

## Alternativas reais

1. `#[instrument]` do `tracing` direto no adaptador. Rejeitada: captura argumentos por padrão e
   não centraliza allowlist/redação.
2. Cronômetro próprio em `router-auy`. Rejeitada: segunda costura de relógio, impossibilita o teste
   determinístico compartilhado e duplica a política de `commons_auy`.
3. Medir só no benchmark externo. Rejeitada: não prova a emissão por função nem a ausência de
   custo com `DEBUG` desligado.

## Escolha

Todas as funções instrumentadas usam as macros de `commons_auy` (exemplos em `src/adapter.rs`,
`src/asset.rs`, `src/policy.rs`, `src/registry.rs`). Os gates `obs.instrument.coverage`,
`obs.instrument.skip_all`, `obs.instrument.targets` e `obs.instrument.elapsed_ns` rodam em
`./tools/verify.sh`, com prova em `tests/observability.rs`, `tests/telemetry_timing.rs` e
`tests/telemetry_zero_cost.rs`.

## Consequência

- Um vocabulário de campos, um relógio e uma política de redação para todo o crate.
- `route.obs.function_timing` tem oráculo derivado e contraexemplo executável no `MODULE.md`.
- A cobertura por operação é verificada: `tools/check_instrumentation.sh` exige 40 pares `op/target`, e `tests/observability.rs` prova o par `enter`/`exit`, o target e o `elapsed_ns`.
- `benches/profile_ops.rs` agrega `elapsed_ns` por operação e mede as funções sem subscriber; `benches/overhead.rs` mede o custo agregado da requisição.

## Não provado

Overhead em produção, contagem de alocações dentro do crate (o crate proíbe `unsafe` e o harness de alocação é externo) e custo com subscribers de terceiros.

## Gatilho de reavaliação

Necessidade de campo novo fora da allowlist, evidência de custo mensurável com `DEBUG` desligado
ou exigência de exportação OTLP pelo próprio roteador (o root deve continuar instalando o exporter).
