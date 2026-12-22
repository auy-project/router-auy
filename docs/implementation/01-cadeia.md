# Cadeia de implementação

Ordem de dependência, não de desejo. Cada fase termina com o critério de validação rodando; fase
seguinte não começa com teste vermelho não resolvido.

> Gates `auy gen`, `ctx` e `verify module=route --strict` não existem neste workspace: estão `not_run`
> com dono `auy-router`; o comando disponível é `./tools/verify.sh` (sem `--strict`).

```mermaid
flowchart LR
  P0[P0 Base] --> P1[P1 Contrato]
  P1 --> P2[P2 Registry]
  P2 --> P3[P3 Params e link]
  P2 --> P4[P4 Condicional]
  P4 --> P5[P5 Política]
  P3 --> P6[P6 Autoridade]
  P5 --> P6
  P6 --> P7[P7 IA]
  P7 --> P8[P8 Derivados]
  P8 --> P9[P9 Medição]
  P9 --> P10[P10 fire-test]
```

---

## P0 — Base do módulo e do crate

**Objetivo.** Existir como crate Rust verificável, com `MODULE.md` coerente e sem dívida estrutural.

**Entregáveis.**

- Workspace e crate `router-auy` (biblioteca), `Cargo.toml` com versões pinadas e `Cargo.lock`.
- `rust-toolchain.toml` fixado; `src/lib.rs` com `#![forbid(unsafe_code)]` e `#![deny(missing_docs)]`.
- Módulos previstos: `contract`, `error`, `mount`, `link`, `policy`, `adapter` (axum), `registry`.
- `MODULE.md` com `read_first` apontando para ≤ 5 arquivos que existem.
- Nenhuma dependência de `auy`, `auth-auy`, `html-auy` ou `template-auy` no crate de contrato.

**DoD.**

- [ ] `cargo check -p router-auy` verde.
- [ ] `cargo tree -p router-auy` não lista os crates proibidos.
- [ ] `read_first` ≤ 5 arquivos; `ctx` `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`).
- [ ] `./tools/verify.sh --strict` < 60 s e duas execuções idênticas.
- [ ] Todo caminho de `read_first` existe (teste de script, não inspeção).
- [ ] Nenhum `Response` ou `IntoResponse` próprio no crate.
- [ ] `mount.test` resolvido: arquivo real ou teste colocalizado (ADR-route-009).

**Validação.**

| Comando | Esperado |
|---|---|
| `cargo check -p router-auy` | verde |
| `cargo tree -p router-auy` | sem `auy`, `auth-auy`, `html-auy`, `template-auy` |
| `read_first` ≤ 5 arquivos (via `./tools/verify.sh --strict`) | ≤ 5 arquivos; `ctx` `not_run` |

**Depende de:** nada. **Risco:** R7 (read_first).

---

## P1 — Contrato mínimo e tipos

**Objetivo.** Fechar os tipos que o resto do crate consome, sem I/O e sem regra de negócio.

**Entregáveis.**

- `OperationId` newtype validado: 1–128, `[A-Za-z0-9_.-]`, não vazio.
- `RouteSpec` selado: `OP`, `METHOD`, `AUTH`, `Params: TypedPath + DeserializeOwned`, `Body`,
  `Output`. Sem `const PATH`; path vem de `Params::PATH`.
- `AuthRequirement` (requisito, não concessão), porta `Authorizer` (`decide` assíncrono) e `Grant` selado com contexto opaco.
- `ResponsePolicy` (headers, cookie, cache), `CachePlan`, `VaryKey` canônico, `Conditional`, `ETag`.
- `RouteError` e `RouterError` com envelope canônico (`code`, `message`, `reproduce`, `hint?`,
  `retryable?`).
- `EffectClass`, `Budget`, `OriginPolicy`, `SsePolicy` como tipos do contrato (sem protocolo).

**DoD.**

- [ ] `RouteSpec` não pode ser implementado fora do crate (compile-fail `sealed.outside_crate_rejected`).
- [ ] `OperationId::new` rejeita vazio, > 128, caractere fora do conjunto e segmento vazio.
- [ ] `VaryKey` deduplica e ordena canonicamente.
- [ ] `ETag` distingue forte de fraco (`W/`), e `If-Match` só aceita forte.
- [ ] Nenhum tipo público usa `unwrap`/`expect` em caminho de construção.
- [ ] `cargo doc -p router-auy --no-deps` sem warning.
- [ ] Teste de tipo garante que `Params` é `TypedPath` e que `Path<String>` não implementa.

**Validação.**

| Comando | Esperado |
|---|---|
| `cargo nextest run -E 'package(router-auy)'` | testes de tipo verdes |
| `cargo test -p router-auy --test trybuild` | casos selados falham como esperado |

**Depende de:** P0. **Decisão:** D-A1 (porta), R6.

---

## P2 — Montagem e registry fechado

**Objetivo.** Uma operação entra uma vez; o registry fecha em `finish`; conflito é erro, não panic.

**Entregáveis.**

- `Routes<S>` com `new`, `mount`, `mount_raw`, `finish`.
- `mount` infere a operação de `Ctx<R>` e envolve o handler em um decorator; `mount_raw` aceita tuplas de extractors do axum.
- `RouteEntry` com `OperationId`, método, path, requisito de auth, efeito e orçamento.
- `finish() -> Result<App, RouteError>`; registry imutável em `Arc<[RouteEntry]>`.
- `App` é `Service<Request>`; `serve` é método sobre ele, sem `Router` cru público.
- Mapeamento `404`/`405` para `unmatched.operation`, com `Allow` no `405`.

**DoD.**

- [ ] `dispatch.unknown_operation_fails_loud`: operação desconhecida devolve envelope com opções válidas e nenhuma ação padrão.
- [ ] `method_not_allowed_lists_allow`: path conhecido, método errado → `405` + `Allow`.
- [ ] `route_conflict_names_opponent`: conflito de path normalizado nomeia método, path e oponente.
- [ ] `duplicate_operation_rejected`: mesmo `OperationId` duas vezes falha em `finish`.
- [ ] `finish_never_panics`: entradas malformadas e conflitos retornam `RouteError`.
- [ ] `merge` absoluto não cria prefixo dinâmico; conflito parcial é detectado.
- [ ] Após `finish`, `Router::clone` é O(1) e não há registro dinâmico.
- [ ] Nenhum lookup de registry no caminho comum (inspeção + benchmark em P9).

**Validação.**

| Comando | Esperado |
|---|---|
| `cargo nextest run -E 'package(router-auy)' -- dispatch.unknown_operation_fails_loud` | verde |
| `cargo nextest run -E 'package(router-auy)' -- route_conflict_names_opponent` | verde |

**Depende de:** P1.

---

## P3 — Params tipados e link

**Objetivo.** Nenhum handler público recebe `Path<String>`/`HashMap`; nenhum link é string montada.

**Entregáveis.**

- Newtypes de domínio nos params, validação no `Deserialize` do newtype.
- `link::<R>(&R::Params) -> Uri` via `TypedPath::to_uri`, sem segundo compilador.
- Esquema de URI: relativo ou `http(s)` de conjunto fechado; `javascript:` e `data:` recusados.
- Fixtures `trybuild`: `Path<String>`, captura órfã, verbo errado, troca de newtypes.

**DoD.**

- [ ] `ui.path_string_rejected` (trybuild).
- [ ] `link.renamed_route_breaks_compile`: renomear o path quebra a compilação.
- [ ] `link.orphan_capture_rejected`.
- [ ] `link.newtype_swap_rejected`.
- [ ] Nenhuma interpolação manual de URL interna em `src/` (grep vazio para `format!("/`).
- [ ] Percent-encoding vem do derive, não de código próprio.
- [ ] Params inválidos viram `route.invalid_params`, nunca chegam ao caso de uso.

**Validação.**

| Comando | Esperado |
|---|---|
| `cargo test -p router-auy --test trybuild` | sete casos compile-fail esperados |
| `cargo nextest run -E 'package(router-auy)' -- link.` | verde |
| `rg -n 'format!\("/' src` | vazio |

**Depende de:** P2.

---

## P4 — Condicional, `HEAD` e `Range` antes do caso de uso

**Objetivo.** `304`/`HEAD`/`412` resolvem antes de banco, render ou leitura de asset.

**Entregáveis.**

- `resolve_conditional(req, plan, ports) -> Conditional`.
- Fonte do validador declarada: asset pelo manifesto; SSR por versão de representação no
  `CachePlan`; operação sem corpo por versão declarada. Nunca `sha256(body)` por request.
- `If-None-Match` completo: lista, `*`, comparação fraca, OWS, header case-insensitive.
- `If-Modified-Since` só como fallback sem ETag; `If-Match`/`If-Unmodified-Since` antes do efeito.
- Endpoint `HEAD` explícito por operação `GET`, mesmos headers (incluindo `Content-Length`), sem corpo.
- `304` com `ETag`, `Cache-Control`, `Vary` e `Date`; sem corpo.
- `Range`/`If-Range` para asset: range único, `206`, `Content-Range`, `416`, limite de tamanho.

**DoD.**

- [ ] `cache.conditional_skips_use_case`: contador do caso de uso não incrementa.
- [ ] `head.skips_use_case_and_body`: sem corpo, headers iguais aos do `GET`.
- [ ] `if_match.before_effect`: `412` sem caso de uso.
- [ ] `if_none_match.lists_and_star`.
- [ ] `if_modified_since.only_without_etag`.
- [ ] `range.single_and_limit`: `206`, `Content-Range`, `416` fora do tamanho.
- [ ] `etag.strong_only_for_bytes`: validador de versão é fraco.
- [ ] `304` não carrega corpo e não lê banco.

**Validação.**

| Comando | Esperado |
|---|---|
| `cargo nextest run -E 'package(router-auy)' -- cache.conditional_skips_use_case` | verde |
| `cargo nextest run -E 'package(router-auy)' -- head.` | verde |

**Depende de:** P2. **Decisão:** R8, D-A5.

---

## P5 — Política de resposta canônica

**Objetivo.** Headers, cookies, cache e assets são projeção de uma estrutura tipada, não escolha do handler.

**Entregáveis.**

- `HeaderSet` canônico e ordenado; valores `HeaderName`/`HeaderValue`; nenhum CRLF possível.
- CSP estruturada: nonce em HTML, `default-src 'none'`, `base-uri 'none'`, `form-action 'self'`,
  `object-src 'none'`, `frame-ancestors` do manifesto; report-only antes de enforce.
- `CookiePolicy`/`COOKIES`: `__Host-` por default, `Secure`, `HttpOnly`, `SameSite`, `Path=/`, sem `Domain`,
  valor do root.
- Classes de cache: asset imutável, documento `private`, erro e autenticado `no-store`.
- `Vary` fechado por `VaryKey`; `Vary: Cookie` só em cache privado.
- `Assets::from_manifest`: chave → bytes/metadados; sem filesystem; traversal, `..`, `\`, NUL e
  percent-encoding duplo rejeitados.
- Golden `golden/route/mount.json` + sidecar de oito chaves.

**DoD.**

- [ ] `headers.canonical_order` com ordem estável no golden.
- [ ] `headers.no_crlf`: valor com `\r\n` recusado na conversão tipada.
- [ ] `cookie.scoped_by_root`: atributos emitidos e valor injetado pelo request descartado.
- [ ] `vary.closed_set`: header fora do conjunto não entra em `Vary`.
- [ ] `cache.authenticated_private`: resposta com sessão não é compartilhável.
- [ ] `assets.unknown_key_404`.
- [ ] `assets.path_traversal_rejected`: `../`, `%2e%2e`, `\`, NUL.
- [ ] `assets.head_no_body_read`: `HEAD` não lê o corpo.
- [ ] Golden/sidecar `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`); nenhum derivado editado à mão.

**Validação.**

| Comando | Esperado |
|---|---|
| `cargo nextest run -E 'package(router-auy)' -- headers.` | verde |
| `cargo nextest run -E 'package(router-auy)' -- assets.` | verde |
| `./tools/verify.sh --strict` | golden `not_run` (dono `auy-router`) |

**Depende de:** P4. **Decisões:** R5, D-A2, D-A3, D-A4; ADR-route-002, 003, 004.

---

## P6 — Autoridade e hardening

**Objetivo.** Ordem fixa, decisão por requisição, CSRF antes do efeito, boot que recusa manifesto inseguro.

**Entregáveis.**

- Pipeline fixo: parse → normalize → match → `405`/`Allow` → `Host`/origem → auth (porta) →
  params → condicional → guards (CSRF, content-type, corpo, limites) → caso de uso → projeção →
  telemetria.
- `Host` e absolute-form validados contra o manifesto; `OPTIONS` de preflight com `Vary: Origin`;
  `TRACE`/`CONNECT` rejeitados.
- CSRF: origem antes da auth; token assinado ligado à sessão; `SameSite` complementar; JSON exige
  `application/json`; login/logout também protegidos.
- Limites: header, corpo por operação, tempo, concorrência, fila e rate limit com `Retry-After`.
- Cadeia de proxy: `trusted_proxies` em CIDR, hops limitados, `Forwarded`/`X-Forwarded-For` só de
  peer confiável; IP de 0-RTT não é autoridade.
- `IpPolicy` e rate limit como política do adaptador: negam, não concedem.
- Regras de boot de `07` §8, cada uma com manifesto de teste; relatório de postura por origem.

**DoD.**

- [ ] `auth.order_does_not_grant`: trocar camadas não amplia acesso.
- [ ] `origin.denied`: `Origin` fora da allowlist falha; `Sec-Fetch-*` não é autoridade.
- [ ] `csrf.before_effect`: sem token, token trocado e replay falham antes do caso de uso.
- [ ] `405.before_401` e `401.before_body`.
- [ ] `proxy.untrusted_xff_ignored`: peer não confiável não escolhe IP.
- [ ] `ip.not_authority`: IP sozinho não autentica nem autoriza.
- [ ] `rate_limit.structured_429`: `Retry-After` tipado, `retryable:true`, sem ação padrão.
- [ ] `boot.rejects_unsafe_manifest`: tabela de manifestos inseguros falha no boot, não em aviso.
- [ ] Nenhuma dependência de `auth-auy` no contrato; `Grant` só vem da porta.
- [ ] `posture.deterministic`: mesmo manifesto, mesmo relatório.

**Validação.**

| Comando | Esperado |
|---|---|
| `cargo nextest run -E 'package(router-auy)' -- csrf.` | verde |
| `cargo nextest run -E 'package(router-auy)' -- boot.` | verde |
| `cargo nextest run -E 'package(router-auy)' -- proxy.` | verde |

**Depende de:** P3, P5. **Decisões:** R1, R10, R11; D-A1, D-A6, D-A7; ADR-route-001, 006, 007, 008.

---

## P7 — Projeções de IA

**Objetivo.** A mesma operação vira ferramenta MCP, ferramenta declarativa WebMCP e evento AG-UI, sem segundo registro.

**Entregáveis.**

- `OriginPolicy` por operação e por projeção; `exposedTo` (dono) e `fromOrigins` (chamador).
- MCP: `tools/list` do registry filtrado por origem e decisão; `tools/call` pelo `OperationId`;
  `Input` validado antes do caso de uso; `Mcp-Session-Id` opaco; sem autoridade de sessão.
- WebMCP: metadados para a forma declarativa (`toolname`, `tooldescription`, `toolparamdescription`,
  `toolautosubmit`), `Permissions-Policy: tools=(self)`, nome 1–128, sem lista imperativa paralela.
- AG-UI: SSE com duração, máximo de eventos, heartbeat e backpressure fechada; `tool.proposed`
  referencia `OperationId`; evento nunca executa ferramenta; `interrupt.requested` abre HITL.
- HITL: diff nomeado, confirmação humana, retomada idempotente por `confirmation_id`.

**DoD.**

- [ ] `mcp.tool_outside_registry`: ferramenta fora do registry falha com opções.
- [ ] `mcp.session_not_authority`: sessão válida sem decisão não executa.
- [ ] `mcp.input_before_effect`.
- [ ] `webmcp.origin_exposed_only`: iframe sem `allow="tools"` ou origem não exposta falha.
- [ ] `agent.sse_budget_closes`: teto encerra com evento estruturado.
- [ ] `agent.event_never_executes_tool`.
- [ ] `hitl.agent_cannot_self_confirm` e `hitl.resume_no_duplicate_effect`.
- [ ] `projection.parity`: para cada operação, validação, decisão, orçamento e envelope são os mesmos nas projeções declaradas.

**Validação.**

| Comando | Esperado |
|---|---|
| `cargo nextest run -E 'package(router-auy)' -- mcp.` | verde |
| `cargo nextest run -E 'package(router-auy)' -- agent.` | verde |
| `cargo nextest run -E 'package(router-auy)' -- projection.parity` | verde |

**Depende de:** P6. **Decisões:** ADR-route-010, 011.

---

## P8 — Derivados, golden e gates

**Objetivo.** Fechar o módulo como membro AIOA: derivados determinísticos e `verify` como único pronto.

**Entregáveis.**

- Golden e sidecar: `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`); registry dump (superfície) derivado, nunca editado à mão.
- `./tools/verify.sh`, `secrets.absent` e orçamento de `read_first` são os gates locais; `--strict` encerra `false` por `not_run`.
- ADRs no mesmo diff das mudanças de contrato.
- Teste de remoção para todo gate tocado.

**DoD.**

- [ ] `./tools/verify.sh` (sem `--strict`) é o sinal local; `--strict` não é selo de pronto (golden `not_run`, dono `auy-router`).
- [ ] `read_first` ≤ 5 arquivos; `ctx` `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`).
- [ ] Golden `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`); nenhum derivado editado à mão.
- [ ] `secrets.absent` verde, com teste de remoção (falso positivo, falso negativo, `value_echoed:false`).
- [ ] Nenhum caminho absoluto, timestamp gerado ou UUID em golden/ctx.
- [ ] Toda ADR disparada está no diff (`verify.only_gate`).
- [ ] Desligar cada gate novo não muda diff, erro ou custo → gate removido.

**Validação.**

| Comando | Esperado |
|---|---|
| `./tools/verify.sh` (sem `--strict`) | falhas acumuladas e `not_run` nomeado; `--strict` `false` por desenho |
| `read_first` ≤ 5 arquivos | ≤ 5 arquivos; `ctx` `not_run` |
| golden `not_run` (dono `auy-router`) | próximo comando `./tools/verify.sh --json` |

**Depende de:** P7.

---

## P9 — Medição e remoção

**Objetivo.** Provar que o router muda diff, erro ou custo; cortar o que não muda.

**Entregáveis.**

- Baseline `axum` equivalente (mesmas rotas, sem o contrato) e `router-auy` no mesmo runner.
- Medição local: p50/p95/p99, erro, CPU, RSS, alocações, `git_sha`, versões pinadas, população. `auy measure` `not_run` (dono `auy-router`).
- Teste de remoção por mecanismo: registry, condicional, CSRF, projeções, superfície derivada.
- Relatório de decisão: manter, encolher ou remover.

**DoD.**

- [ ] Baseline e router medidos com o mesmo payload, warmup e commit.
- [ ] Números publicados com instrumento, runner e população.
- [ ] Nenhuma afirmação de ganho sem a linha correspondente.
- [ ] Mecanismo sem delta em diff/erro/custo removido (ou justificado por risco nomeado).
- [ ] Overhead declarado e comparado ao orçamento da ADR.

**Validação.**

| Comando | Esperado |
|---|---|
| medição local | `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`) |
| tese fora deste workspace | `not_run` (dono `auy-router`; próximo comando `./tools/verify.sh --strict`) |

**Depende de:** P8.

---

## P10 — Integração ao `fire-test`

**Objetivo.** Provar o router em um consumidor real, substituindo o servidor escrito à mão sem perder comportamento observável.

**Entregáveis.**

- Adaptador do `fire-test` consumindo `router-auy`.
- Assets servidos do manifesto `site/integrity.json`, não de `fs::read` arbitrário.
- `304`/`HEAD` antes do caso de uso; headers canônicos; CSRF no formulário; cookies `__Host-`.
- Remoção do `serve.rs` antigo só depois da paridade.

**DoD.** Detalhado em [`03-fire-test.md`](03-fire-test.md):

- [ ] Paridade de status, corpo, SRI e idempotência.
- [ ] Nenhum hash de corpo por requisição e nenhum I/O bloqueante no async.
- [ ] Casos hostis (CSRF cross-origin, XSS refletido, cookie tossing, cache poisoning) com prova no browser.
- [ ] Benchmark antes/depois com runner e commit.
- [ ] `fire-test` verde com o router e código antigo removido.

**Depende de:** P9.
