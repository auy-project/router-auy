# Changelog

Todas as mudanças notáveis do crate `router-auy`, em termos de quem usa, na ordem SemVer.
A política está em `project-guidelines/docs/11-publicacao-semver.md`. `0.2.0` e `0.2.1` foram
publicadas no crates.io em 2026-12-21; `0.3.0` prepara a superfície de storage.

## [0.3.0] — 2026-12-22

Quebra para `0.2.x`: o preflight CORS deixa de refletir `Access-Control-Request-Headers` e passa a
exigir allowlist; `CsrfRoute` fica `#[non_exhaustive]` e ganha `Capability`; `BodyStream` impõe o
orçamento de bytes. Em `0.y.z`, a quebra sobe `y`.

### Adicionado

- Política de segurança por rota: `RouteSpec::REFERRER_POLICY` (default
  `StrictOriginWhenCrossOrigin`), `RouteSpec::CROSS_ORIGIN_RESOURCE_POLICY` (`Option`),
  `#[route(..., referrer_policy = ..., corp = ...)]`, `ReferrerPolicy` e
  `CrossOriginResourcePolicy`; override vale também em erros da rota e vence o handler.
  `SecurityHeaders::cross_origin_resource_policy(...)` e `cross_origin_opener_policy(...)`.
- CORS declarativo: `OriginPolicy::with_allowed_headers(...)`, `cors_allow_headers = [...]` e
  validação de header no preflight; `Access-Control-Allow-Headers` só sai da allowlist.
- Capability de upload: `CsrfRoute::Capability("motivo")` e `#[route(..., csrf = capability(...))]`;
  rota pública, sem cookie de sessão, sem exigir allowlist de origem; se `Origin` vier, a
  allowlist continua obrigatória.
- Conteúdo não confiável em stream: `untrusted::Untrusted` (headers a partir de tipo, nome,
  `length` e `repr_digest` opcionais) e `serve_untrusted_stream` para `200` sem bufferizar nem
  recalcular digest; `Untrusted::headers`/`apply_headers` para `206`/`304`/`416`.
- Helpers HTTP públicos para storage: `evaluate_conditional_representation`, `ByteRange`,
  `RangeDecision`, `evaluate_range` e `unsatisfiable_content_range`; `AssetVersion::from_digest`,
  `asset::versioned_cache` e `asset::ASSET_CACHE`.
- `Ctx::body_stream()` cobra `BUDGET.body_bytes` por frame e devolve `RouteError::BodyTooLarge`
  ao ultrapassar o limite, encerrando o stream.
- Resposta de erro ou redirect com `HANDLER_CACHE` recebe `Cache-Control: no-store`.
- ADR 0017 registra a superfície para storage, capabilities e stream.

### Mudado

- `SecurityHeaders::cross_origin(bool)` passa a ligar/desligar `CORP` e `COOP` em conjunto;
  `cross_origin_resource_policy` e `cross_origin_opener_policy` controlam cada um à parte.
- Preflight CORS só concede `Access-Control-Allow-Origin`/`Methods`/`Headers` quando origem,
  método e todos os headers pedidos foram declarados; o middleware não duplica CORS no
  `OPTIONS` de preflight.
- `Adapters` aplicam `Referrer-Policy` da rota em respostas de sucesso e de erro; `CORP` da rota
  sobrescreve o default global.

## [0.2.1] — 2026-12-21, publicado

### Adicionado

- Superfície de consumo sem `axum`: `Body`, `Request` e `Response` canônicos do adaptador, `response::{empty, text, html}`, `Ctx::state::<S>()`, `Ctx::header(name)` e `BodyStream` com `.next().await` (`futures_core::Stream`); o prelude exporta os tipos do router, `http` e `bytes`; ADR 0016 registra a decisão.
- `router_auy::multipart::MultipartError` reexportado e superfície multipart documentada como stream do router (`MultipartStream`, `Field`).
- Invariante `route.ctx.state_typed`; `tests/consumer_surface.rs` cobre estado, headers, resposta textual, `Project`, params, query, cookie, form, bytes e multipart sem `axum::`.

### Mudado

- O estado do app passou a ser lido por `ctx.state::<S>()` (tipo divergente devolve `None`); `Ctx::body_stream()` devolve `BodyStream`, que implementa `futures_core::Stream` e oferece `.next().await`.
- `untrusted_file` e `Asset::document_response` devolvem `Response` do router; exemplos e documentação de consumo (README, USAGE, SKILL, llms e `examples/minimal.rs`) não citam `axum::` nem exigem a dependência `axum`.
- `futures-core` entra como dependência opcional da feature `axum-adapter` para o contrato `Stream` de `BodyStream`.

## [0.2.0] — 2026-12-21, publicado

Quebra total em relação a `0.1.0`.

### Adicionado

- Superfície v2: `#[route]`, `#[middleware]`, `#[app]` e `scope!`, com `Ctx<R>` como extractor único.
- `#[route(..., body = T, query = Q, output = T)]`: corpo e query são validados antes do handler e a saída é projetada com `Project`.
- `Ctx::decoded_body()`, `Ctx::decoded_query()`, `Ctx::extension::<T>()` e `Ctx::queries(name)` para leitura tipada.
- Middleware tipado, por rota e global, com paths qualificados preservados.
- Configuração por `with:` antes do `mount` e fechamento do registry por `finish() -> Result<App, RouteError>`.
- ADR 0004 (superfície v2), 0005 (path `:id` e query repetida), 0006 (hardening) e 0007 (validação declarativa de entrada e saída).
- Dossiê alinhado ao padrão AUY: `USAGE.md`, `SKILL.md`, `llms.txt` e `llms-full.txt`, com README e este changelog atualizados.
- `#[route]` passa a emitir `last_modified`, `handler_cache`, `head_static`, `content_type`, `vary`, `cookie = session("...")`, `form_method`, `preload` e `indexable`; `ctx.extension::<State<S>>()` expõe o estado do app ao handler.
- ADR 0008 (opções de política de resposta na macro), decidida pelo teste final do `fire-test`.
- `Forwarded` (RFC 7239) em `client_ip`, `OriginPolicy::with_credentials()`/`with_readable_headers()`, opções `#[route(..., cors_credentials, cors_expose)]`, `Asset::repr_digest()` e `Routes::with_response_headers([...])`; ADR 0009 registra as escolhas.
- `Asset::document_response(&Method, &HeaderMap)` para documentos selados em operações com `HANDLER_CACHE`: `200`/`304`/`412`, `HEAD` sem corpo, `ETag`, `Repr-Digest`, `Content-Type`, `Content-Length` e `Cache-Control: public, no-cache`; ADR 0010 registra a decisão.
- Opção `#[route(..., csp = strict|same_origin|CAMINHO)]` e `Csp::STATIC`: `script-src 'self' 'nonce-{nonce}'` sem `strict-dynamic`, `style-src 'self' 'unsafe-inline'` e caminho para `Csp` com hashes por página; corrigido o bloqueio de scripts e estilos no `fire-test`; ADR 0011 registra a decisão.
- Limite de 500 linhas por arquivo editável, com `tools/check-file-length.sh` promovido a gate `size.file_length`; `adapter`, `policy`, `contract`, `authority`, `registry` e `asset` fatiados sem mudar API; ADR 0012 registra a decisão.
- Opção `csp = inline` e preset `Csp::INLINE`: `script-src 'self' 'unsafe-inline'` sem nonce/hash de script, para código inline que muda com frequência; `PORTAL_CSP` do `fire-test` declara a origem do plugin VLibras; ADR 0013 registra a decisão.
- Invariante `asset.cache.immutable`: `AssetVersion` canônico gerado pelo `router-auy`, `CachePlan::public` recusa prazo acima de 1 dia em compilação, campos de `CachePlan` fechados ao consumidor, e URL de asset sem `?v=` exato devolve `404`. Todo asset do `fire-test` passou a ser versionado pelo binário `assemble`; ADR 0014 registra a decisão.
- `Ctx::body_stream()` expõe os frames do corpo sem bufferizar; `RouteSpec::BODY_DECODER`, `BodyDecoder`, `BodyFuture` e `#[route(..., body_decoder = path)]` permitem decodificadores fornecidos pelo consumidor sem tocar em `mount_raw`; ADR 0015 registra a decisão.
- Feature opcional `multipart` com `router_auy::multipart::{decode, FromMultipart, TextFields}`: `multipart/form-data` é decodificado antes do handler, com limite da rota e stream disponível para arquivos.

### Mudado

- `#[route]` exige METHOD; `:id` é traduzido em macro para `{id}` do `matchit`. `get_route!`, `route!` e `params!` foram removidos; `mount`/`mount_raw` permanecem só como costuras `doc(hidden)` da macro e de testes.
- Defaults fechados: autenticação por default, efeito derivado do método e cache público resolvido só em leitura pública. Autoridade, CSRF e headers canônicos não têm opt-out.
- `scope!` prova duplicidade de método+path e de operação em compile time.
- `RouteSpec::Query` passou a ser type associado obrigatório; implementações manuais declaram `type Query = ();`.
- `CachePlan` deixou de ter campos públicos: consumidores usam `PRIVATE`, `NO_STORE`, `public`, `versioned`, `asset` e `with_last_modified`. `CachePlan::ASSET` foi substituído por `CachePlan::asset(AssetVersion)`.
- Cache versionado permite o preset canônico de 1 ano imutável (`CachePlan::asset`/`ASSET_CACHE`); sem hash o teto permanece 86400 s. A macro continua emitindo só prazo curto e `RouteSpec::CACHE` é const, então o plano longo vive no asset montado.
- Grafo de publicação reduzido a dois crates: `router-auy-macros-core` foi fundido em `router-auy-macros` como módulo privado `codegen`; o consumidor continua declarando só `router-auy`.

### Corrigido

- `Origin` presente e inválido é negado; bearer sintático não dispensa CSRF; só decisão verificada do authorizer muda a exigência.
- Middleware executa sob `TIMEOUT` e `max_concurrent`, depois de autoridade e do atalho `304`.
- ETag considera `Vary` e os valores atuais dos headers; `HANDLER_CACHE` emite `Vary`.
- Envelope HTTP não expõe `reproduce`, hints de boot nem path cru; esses campos existem só no envelope de diagnóstico.
- Corpo acima do limite retorna `413`; mídia não suportada retorna `415`; sintaxe inválida retorna `InvalidRequest`.
- `CspNonce` tem `Debug` redigido.
- `#[app(middleware = [...])]` aplica middleware global; paths qualificados de middleware resolvem para o wrapper gerado no módulo declarado.
- A macro recusa em compile time sintaxe de path não suportada: opcionais, regex, catch-all, `?`/`#`, capturas duplicadas e mais de 26 capturas.
- `HEAD_STATIC` deixou de executar o handler; `Range` multi-faixa é ignorado conforme RFC 9110 §14.2; `Vary: Origin` só é emitido em origem cross-origin declarada.
- `Forwarded` tem precedência sobre `X-Forwarded-For`; CORS só dá grant a método registrado no preflight; `Repr-Digest` acompanha `200`/`206`/`304` e conteúdo não confiável; headers globais do consumidor falham no boot se invadirem o baseline.
- Decoders de corpo, inclusive `multipart`, passaram a usar `BUDGET.body_bytes` em vez do default de 2 MB do axum; o limite é aplicado antes da extração, e acima dele a resposta é `413`. `router_auy::multipart::field_error` reconhece `LengthLimitError` na cadeia de erro e `TextFields` também preserva `413`.

## [0.1.0] — 2026-12-19, não publicado

Primeira versão preparada para publicação. A tag `v0.1.0` está pendente: a versão ainda não
está no crates.io e não há baseline publicado para `semver-checks`.

### Otimizado

- Um `Arc<RouteRuntime>` por requisição substitui o fan-out de portas; baseline de segurança e origem canônica são preparados no boot; `ETag`, CSRF, `Range` e assets evitam alocação por requisição. Overhead medido caiu de 1.719 para 1.264 ns/req contra axum puro.

### Adicionado

- Contrato tipado `RouteSpec`/`PathParams`, macros `get_route!`/`route!`, link interno tipado e `Ctx<R>` como extractor único do handler.
- Adaptador axum opcional (`axum-adapter`) com `Routes<S>`, `App::serve` e `Service`; `serve` habilita `axum/tokio` e `tokio/net`.
- Política declarada de headers/cookies, validação antes do efeito, `HEAD` derivado de `GET`, `OPTIONS` da rota e `304` condicional.
- Arquivos especiais (robots, sitemap, well-known) e tratamento de conteúdo não confiável.
- Exemplo executável `examples/minimal.rs` e gate local `tools/verify.sh`.
- Identidade completa no manifesto, licença dual, metadados docs.rs e `publish = ["crates-io"]`.

### Mudado

- O manifesto passa a herdar versão, MSRV, licença e repositório de `[workspace.package]`; o pacote empacota somente `src`, README, licenças e este changelog.
- As lints do crate passam a herdar o bloco canônico do workspace (`[lints] workspace = true`).

### Segurança

- Nenhuma mudança de comportamento de runtime nesta versão: autoridade, CSRF e conteúdo não confiável são fronteiras do contrato desde a primeira versão.
- `commons-auy = "0.1.1"` entra no grafo publicado com `version` e publicação prévia; o CI usa `--locked` e revisa o pacote com `cargo publish --dry-run`.
