# Evidência — `router-auy`

**Estado:** `0.5.0` é a árvore da tag `v0.5.0`; `0.2.0`, `0.2.1`, `0.3.0` e `0.4.0` publicados no crates.io;
o upload é feito pelo job de tag do CI, não executado localmente nesta sessão. Este índice declara
**exatamente** o que é medido pelos comandos e o que permanece fora de medição. `--strict` não é
selo de pronto: os `not_run` com dono e `required_at` continuam nomeados no catálogo.

## Medido

| O que é medido | Instrumento | Dono | Próximo comando |
|---|---|---|---|
| Formatação | `fmt.check` via `cargo fmt --all --check` | `auy-router` | `./tools/verify.sh` |
| Tamanho de arquivo editável, testes e documentação inclusive | `size.file_length` via `tools/check-file-length.sh` (teto 500 linhas) | `auy-router` | `./tools/verify.sh` |
| Estrutura de `docs/` e orçamento do README | `doc.structure` via `check_doc_structure` (`README.md` ≤ 60 linhas; árvore canônica) | `auy-router` | `./tools/verify.sh` |
| Lint com todas as features | `lint.clippy` (`--all-targets --all-features --locked -- -D warnings`) | `auy-router` | `./tools/verify.sh` |
| Lint sem features padrão | `lint.clippy.min` (`--all-targets --no-default-features --locked -- -D warnings`) | `auy-router` | `./tools/verify.sh` |
| Exemplos | `example.build` (`cargo build --all-features --locked --examples`) | `auy-router` | `./tools/verify.sh` |
| Testes unitários, integração, UI, sem default e doc | `cargo test --all-features --locked` e variantes | `auy-router` | `cargo test --all-features --locked` |
| Catálogo de gates, estados, dono e `required_at` | `./tools/verify.sh --json` | `auy-router` | `./tools/verify.sh --json` |
| Presença, `skip_all`, targets e `elapsed_ns` de telemetria; 41 operações por nome e target | `tools/check_instrumentation.sh` e `tests/{observability,telemetry_timing,telemetry_zero_cost}.rs` | `auy-router` | `./tools/verify.sh` |
| Custo por requisição do adaptador contra `axum` puro | `cargo bench --bench overhead` (medianas intercaladas; A/B antes e depois) | `auy-router` | `cargo bench --bench overhead` |
| Stream e decoder de corpo, incluindo `multipart` | Testes `body_stream_yields_frames`, `body_stream_enforces_route_budget`, `body_decoder_is_used`, `multipart_decoder_respects_route_budget_over_axum_default` (2,5 MB com `budget` 3,2 MB) e `multipart_decoder_rejects_body_over_route_budget` (3,3 MB, `413` via `field_error`); `cargo test --all-features --locked` e consumidor real com `router-auy/multipart` | `auy-router` | `cargo test --all-features --locked` |
| Superfície de consumo sem `axum` | `tests/consumer_surface.rs` (estado, headers, params, query, cookie, form, bytes e multipart) e teste unitário de `response::{empty, text, html}` | `auy-router` | `cargo test --all-features --locked` |
| Storage/capabilities e conteúdo em stream | `adapter::tests::security_extensions::{capability_route_skips_csrf_and_applies_route_policies, preflight_grants_only_declared_request_headers}`, `adapter::tests::body_extensions::body_stream_enforces_route_budget`, `untrusted::tests::stream_response_keeps_metadata_without_recomputing`, `registry::entry::tests::csrf_capability_requires_public_auth_without_origin_allowlist` e `adapter::tests::group_04::{asset_conditional_range_and_head, asset_is_served_with_content_identity}` | `auy-router` | `cargo test --all-features --locked` |

Números de latência só são publicados com instrumento, commit, população e versões fixadas. A
contagem de alocações vive em harness externo: o crate proíbe `unsafe` e não a mede.

### A/B desta sessão

Mesmo harness, mesma máquina, `overhead -- 3000` e `profile_ops -- 2000`, antes e depois da
consolidação de runtime, fallback estático, origem canônica compilada, validador/ETag de uma
alocação, assets por referência e nonce compartilhado:

| Medida | Antes | Depois |
|---|---:|---:|
| `router-auy` mediano | 2.197 ns/req | 1.783 ns/req |
| `axum` puro mediano | 478 ns/req | 519 ns/req |
| overhead do adaptador | 1.719 ns/req (4,6×) | 1.264 ns/req (3,4×) |
| `router.call` sem subscriber | 3.766 ns/req | 3.282 ns/req |
| `policy.validator` | 17 ns/op | 5 ns/op |
| `policy.apply` | 209 ns/op | 197 ns/op |

O `axum` puro variou junto entre execuções; a comparação que importa é o overhead absoluto.
`asset.new` subiu de 340 para 403 ns/op porque o `Content-Range` de `416` passou a ser
precompilado no boot — trabalho retirado de toda requisição de asset.

Depois disso, `mount(handler)` passou a ser a forma padrão e o bench de overhead passou a medir
o decorator que extrai `Ctx<R>`: `router-auy` 1.849 ns/req, axum puro 503 ns/req, overhead
1.346 ns/req (3,7×). A diferença de ~82 ns/req em relação à forma `mount_raw` anterior é o custo
real da ergonomia — extração de `Ctx`, sem `Box` e sem `dyn`. `router.call` ficou em
3.287 ns/req, `policy.validator` em 4 ns/op e `policy.apply` em 200 ns/op.

Com a superfície v2 (atributos, `scope!`, `#[app]` e middleware tipado), o mesmo harness mediu
`router-auy` 1.896 ns/req, axum puro 510 ns/req e overhead 1.385 ns/req (3,7×). O aumento de
~39 ns/req em relação ao `mount` de `0.1.0` é o loop de middleware no caminho quente: um ponteiro
de função por rota, instrumentado com `auy_trace_result!` e desligado quando DEBUG está off.
`router.call` ficou em 3.586 ns/req, `policy.validator` em 67 ns/op e `policy.apply` em 216 ns/op.
Os números de `policy.*` variaram entre execuções; a comparação de overhead absoluto é a estável.

Depois do hardening (origem fail-closed, bearer verificado, middleware sob orçamento, validador com
`Vary`, envelope HTTP redigido e extração declarativa de corpo/query), o mesmo harness mediu
`router-auy` 2.077 ns/req, axum puro 515 ns/req e overhead 1.562 ns/req (4,0×). O aumento de
~177 ns/req em relação à medição v2 anterior é o custo combinado das verificações de segurança e
da janela de timeout/concorrência que agora envolve o middleware. `router.call` ficou em
3.728 ns/req, `policy.validator` em 76 ns/op e `policy.apply` em 227 ns/op. Segurança e
determinismo tiveram prioridade sobre performance, conforme `13-otimizacao-determinismo-e-garantia.md`.





## Não medido

| O que não é medido | Por que está fora | Dono | Próximo comando |
|---|---|---|---|
| Paridade visual (pixel/DOM), capturas e orçamento de web vitals | Exige baseline externo e comparação de renderização; não é gate do crate | `e2e` | harness de paridade externo (não existe neste workspace) |
| Navegador, leitor de tela, contraste e jornada E2E | `test.e2e` está `not_run`: não há harness ponta a ponta do adaptador | `e2e` | `./tools/verify.sh --json` |
| Baseline de SemVer | `api.semver` está `not_run`: `cargo-semver-checks` ausente; `0.4.0` já está publicada, mas a árvore `0.5.0` ainda não foi indexada | `api` | `cargo semver-checks` contra `0.4.0` |
| Snapshot de API pública | `api.snapshot` está `not_run`: `cargo public-api` ausente e sem baseline revisado | `api` | `cargo public-api` → `docs/ref/api.txt` |
| Conjunto de exports × `public.contracts` | `surface.exports` está `not_run`: `cargo public-api` ausente; a lista de `MODULE.md` foi reconciliada manualmente nesta revisão | `api` | `cargo public-api` e comparação com `MODULE.md` |
| Atribuição de CPU por função dentro de uma requisição | O gate de instrumentação prova presença/target, não perfil temporal; o mapa vem do bench de operações | `auy-router` | `cargo bench --bench profile_ops` |
| Upload ao crates.io | `pkg.check`/`pkg.dry_run` são `not_run` localmente até `router-auy-macros 0.5.0` estar no registry; a tag `v0.5.0` dispara o job `publish` do CI | `release` | `git push origin v0.5.0` e job `publish` |
| `ctx --brief`, golden, sidecar e orçamento de 5 arquivos / 12.288 bytes | CLI AIOA ausente; `commands.context` é somente `./tools/verify.sh --json` | `auy-router` | `./tools/verify.sh --json` |
| Alocações, CPU, RSS e custo em produção | Fora do benchmark interno; medido só em harness externo | `auy-router` | `cargo bench --bench overhead` e harness externo |
| Sonar, Miri, fuzz contínuo e prova Verus | Gates `not_run` com dono e `required_at` no catálogo | `quality` / `security` / `core` | `./tools/verify.sh --json` |
| Sincronia de lints (`lint.sync`) | `not_run`: divergência adaptada registrada em [ADR 0003](../adr/0003-lints-adaptados.md), não falha silenciosa | `auy-router` | `./tools/verify.sh --json` |
| Sincronia de toolchain (`toolchain.sync`) | `not_run`: divergência adaptada do pin registrada em [ADR 0003](../adr/0003-lints-adaptados.md), sem hash verificado | `auy-router` | `./tools/verify.sh --json` |

Nenhuma linha acima é contada como verde por waiver. O relatório de gate com `claim`/`not_proven`
e `not_run` impresso é a única forma de falar sobre prontidão.
