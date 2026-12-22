---
name: router-auy
description: >
  Declare typed, closed HTTP routes over axum with router-auy: v2 macros,
  closed path syntax, declarative body/query/output, authority before effect,
  budgeted middleware, deterministic error envelopes, and canonical asset versions.
  Load when writing, reviewing, or migrating router-auy code.
category: rust
version: "0.5.0"
tags: [rust, axum, routing, cache, assets, storage]
license: "MIT OR Apache-2.0"
---

# router-auy — uso correto

Use quando escrever, revisar ou migrar código Rust que declara rotas com `router-auy`. O alvo é
código que compila contra a API real de `0.5.0` e preserva o modelo de manifesto fechado.

## Autoridade

`MODULE.md` é o contrato; `llms.txt`, `llms-full.txt` e `USAGE.md` são derivados; esta skill é
autoral e nunca normativa. Em conflito, `MODULE.md` e o rustdoc vencem. O único sinal de prontidão é
`./tools/verify.sh` (`--json` imprime o catálogo; `--strict` promove `not_run` a falha).

`0.2.0`, `0.2.1`, `0.3.0` e `0.4.0` estão publicadas; `0.5.0` é esta árvore e adiciona a origem canônica com dono, erros de domínio, CSRF stateless e a autorização
assíncrona, cookies de auth e a superfície de storage/capabilities. A quebra com `0.1.0` veio em
`0.2.0`; em `0.5.0`, `Sec-Fetch-Site` e CSRF seguem o mecanismo verificado e `CsrfRoute` é
`non_exhaustive` com `Capability` e `Stateless`. `get_route!`, `route!` e `params!` não existem. `mount` e
`mount_raw` existem apenas como costuras `doc(hidden)` da macro e de testes. Declare só
`router-auy` no consumidor: `router-auy-macros` é companion interno.

## Objetivos

- Declarar cada operação com `#[route]`, montá-la com `scope!` e fechá-la com `#[app]`.
- Manter `Ctx<R>` como único argumento do handler e `RouteResult` como assinatura.
- Usar sintaxe de path fechada: literais e capturas `:name`/`{name}`.
- Declarar `body`, `query` e `output` para decodificar antes do efeito e projetar a resposta.
- Manter autoridade, CSRF, headers canônicos e orçamento fora do opt-out do chamador.
- Configurar com `with:` antes de qualquer mount e middleware na ordem declarada.
- Gerar `AssetVersion` no router; nunca escrever `?v=` à mão; reutilizar SHA-256 do upload com
  `AssetVersion::from_digest`.
- Manter storage, assinatura de URL, antivírus e aprovação fora do router; o router dá política,
  stream, range/condicional e entrega de conteúdo não confiável.
- Declarar CORS por allowlist (`cors_allow_headers`) e política de rota (`referrer_policy`, `corp`)
  em superfícies de conteúdo/URL assinada.
- Verificar com testes, fixtures de UI, clippy e `verify.sh`.
- Manter todo arquivo editável em até 500 linhas, testes e documentos inclusive; aprofundar em
  `docs/usage/*.md` em vez de inflar `USAGE.md`.

## Não objetivos

`router-auy` não é segundo roteador, framework HTTP, runtime, session store, gerador de HTML,
sanitizador, `IntoResponse` paralelo nem DSL de path. Não substitui `axum`, `tower` ou o
composition root; não aceita destino escolhido pelo chamador nem autorização global por ordem de
registro.

## Restrições duras

1. `#[route]` exige `METHOD`, `PATH` e `OP` (`module.operation`). O handler vem do último segmento
   de `OP`, salvo `handler = path`.
2. Path: `/items/:id`, `/items/{id}` e `/items/:id/comment/:commentId` valem. `?`, `#`, regex,
   catch-all, captura duplicada e mais de 26 capturas não compilam.
3. `auth` default é `authenticated`; `effect` deriva do método. `auth = public` e
   `effect = consequential` são declarações explícitas, não desligam CSRF nem headers.
4. `scope! { state: S, with: [...], routes: [...] }` configura antes de qualquer mount.
   Configuração depois do mount é `UnsafeManifest` no `finish()`.
5. `RouteSpec::{Params, Query, Body, Output}` são tipos associados obrigatórios. Impl manual
   declara `type Query = ();`.
6. Leitura tipada por `ctx.decoded_body()`, `ctx.decoded_query()`, `ctx.params()`,
   `ctx.queries(name)`, `ctx.state::<S>()`, `ctx.header("name")`, `ctx.extension::<T>()`. Não há
   `parts_mut` nem mapa mutável.
7. `RequestGate::check` roda `early-data` (425), IP, allowlist de `Origin` e rate limit; depois vêm
   `_method`, autoridade, `Sec-Fetch-Site`/CSRF, confirmação, atalho `304`/`412` (fora de
   `handler_cache`), concorrência, middleware, decodificação, nonce e handler (sob `timeout` e
   `max_concurrent`).
8. `#[app(middleware = [...])]` é global; `#[route(..., middleware = [...])]` é da rota. Path
   qualificado `auth::check` chama `auth::__router_auy_middleware_check`.
9. O envelope HTTP traz `code`, `message` e `retryable`; nunca `reproduce`, dica de boot ou path cru.
10. `Project` é o único adaptador de saída. Com `output = T`, devolva `T`, não `Response`.
11. Se um nome de API não estiver documentado aqui, leia `src/lib.rs`, `src/contract/mod.rs`,
    `src/adapter/mod.rs`, `tests/v2_surface.rs` e `USAGE.md`. Nunca invente helper.
12. Opções de resposta pertencem a `#[route]`: `cache`, `last_modified`, `handler_cache`,
    `head_static`, `content_type`, `vary`, `cookie = session("name")`,
    `cookies = [session("__Host-..."), transient("__Host-...", segundos)]`, `form_method`, `csp`,
    `preload`, `indexable`, `origins`, `cors_credentials`, `cors_expose`, `cors_allow_headers`,
    `csrf = exempt("motivo")|capability("motivo")`, `referrer_policy`, `corp`, `budget`,
    `timeout`.
13. Estado do app: `ctx.state::<S>()`; tipo divergente devolve `None`. Sem extractor paralelo ou
    singleton global.
14. `Forwarded` vem antes de `X-Forwarded-For`, da direita para a esquerda, só atrás de proxy
    confiável. `X-Forwarded-Host`/`Proto` nunca são usados; origem canônica é configuração.
15. CORS vem de `OriginPolicy` (`origins`, `cors_credentials`, `cors_expose`,
    `cors_allow_headers`). Preflight de método não registrado ou de header fora da allowlist não
    recebe grant (`Access-Control-Allow-Origin`/`Methods`/`Headers`); `Vary` cobre `Origin` e os
    `Access-Control-Request-*`.
16. Headers do consumidor: `Routes::with_response_headers([...])` antes do mount. Par inválido ou
    tentativa de trocar o baseline falha no boot; `entry().or_insert()` preserva handler e política.
17. `CachePlan` tem campos fechados. Sem hash, `public` limita a 86400 s. `CachePlan::asset(v)` é o
    preset de 1 ano imutável; a macro recusa prazo maior em compile time.
18. URL de asset precisa de `?v=` exatamente igual a `Asset::version()`; ausente ou divergente é
    `404`, nunca downgrade silencioso. `AssetVersion::from_digest(&sha256)` reutiliza o hash do
    upload; `asset::versioned_cache(version, uri)` devolve o cache imutável só quando `?v=` casa.
19. `CsrfRoute::Capability("motivo")` exige `auth = public`, motivo não vazio e nenhum cookie de
    sessão; não exige allowlist de origem quando o cliente não envia `Origin`, mas `Origin`
    presente precisa estar na allowlist. Signature/expiração/replay são do handler/storage; a rota
    é pública e a capability não é autorização de terceiros.
20. `referrer_policy = no_referrer|same_origin|strict_origin_when_cross_origin` e
    `corp = same_origin|same_site|cross_origin` valem para sucesso e erro da rota e vencem o
    handler; `SecurityHeaders` global usa `cross_origin_resource_policy`/`cross_origin_opener_policy`.
21. `Ctx::body_stream()` devolve `BodyStream`; cada frame desconta do total `BUDGET.body_bytes` e o
    excesso vira `RouteError::BodyTooLarge`/`413`, encerrando o stream. `DefaultBodyLimit` continua
    antes da extração.
22. Conteúdo de usuário só sai por `untrusted_file`, `Untrusted::response`/`apply_headers` ou
    `serve_untrusted_stream`; HTML/SVG/JavaScript não têm variante. Em `206`/`304`/`416`, aplique
    `Untrusted::headers`/`apply_headers` e mantenha `Repr-Digest` da representação completa.
23. Download de storage usa `evaluate_conditional_representation`, `evaluate_range`, `ByteRange` e
    `unsatisfiable_content_range` de `router_auy::policy`; não reimplemente `304`/`412`/`206`/`416`.
    Com `handler_cache`, erro/redirect sai com `Cache-Control: no-store`.
24. Autoridade é decisão por requisição: `Authorizer::authorize` continua válido para decisões
    síncronas (`Authorization::session()`); `Authorizer::decide` é assíncrono e devolve
    `Authorization::{session,bearer,capability}`. `with_context(valor)` anexa contexto opaco por
    tipo; o handler lê `Ctx::authorization()` e `Ctx::authorization_context::<T>()`. `Grant` é
    selado no adaptador; `Authorization: Bearer` no request não substitui o `Grant` do authorizer.
    `AuthMechanism::{Bearer,Capability}` do `Grant` dispensa CSRF; `Session` mantém CSRF.
25. CSRF roda depois de `auth` e antes do efeito: header `x-csrf-token` (configurável) ou campo
    `_csrf` (configurável) em `urlencoded`/`multipart`, com corpo restaurado ao handler. Cookie
    declarado com `cookie`/`cookies` valida `__Host-`, `Secure`, `HttpOnly`, `Path=/`, `SameSite` e
    `Max-Age`; `transient("__Host-...", segundos)` limita `Max-Age` ao prazo; `Max-Age=0` aceito
    para deleção; `Set-Cookie` fora da união declarada é recusado. `ConfirmationLedger::decide_async`
    recebe `EffectRequest` com `effect`, `grant`, `headers` e `confirmation` e é consultado depois
    do CSRF, antes do handler.

## Rota mínima

```rust
use router_auy::prelude::*;

#[route(GET, "/busca", "site.search", auth = public)]
#[derive(Deserialize)]
struct Search;

async fn search(_: Ctx<Search>) -> RouteResult {
    Ok(response::empty())
}

#[app]
fn app() -> Result<App, RouteError> {
    scope! { state: (), routes: [Search] }
}
```

`response::{empty, text, html}` constroem `Response<Body>` (`200 OK`; `text`/`html` fixam o
`Content-Type` UTF-8). Sem `handler_cache`, a política da rota continua dona do `Content-Type`.
Saída tipada continua via `output = T` e `Project` (devolva `T`, não `Response`).

## Capturas tipadas

```rust
#[route(GET, "/entry/:id/comment/:commentId", "comment.show", auth = public)]
#[derive(Deserialize)]
struct Comment { id: u64, comment_id: u64 }
```

A macro converte camelCase da captura no campo snake_case. Um campo por captura.

## Entrada e saída declaradas

```rust
use router_auy::contract::Project;
use router_auy::prelude::*;

#[derive(Deserialize)]
struct CreateBody { value: u32 }

#[derive(Deserialize)]
struct Filter { page: Option<u32> }

struct ItemView { value: u32 }

impl Project for ItemView {
    type Body = Body;
    fn project(self) -> Response<Body> {
        response::text(self.value.to_string())
    }
}

#[route(POST, "/items", "items.create", handler = create, auth = public,
        effect = mutating, body = CreateBody, query = Filter, output = ItemView)]
#[derive(Deserialize)]
struct Create;

async fn create(ctx: Ctx<Create>) -> RouteResult<ItemView> {
    let body = ctx.decoded_body().ok_or(RouteError::InvalidRequest { reason: "missing body" })?;
    let _page = ctx.decoded_query().and_then(|query| query.page);
    Ok(ItemView { value: body.value })
}
```

JSON inválido, mídia errada e corpo acima do orçamento nunca chegam ao handler: viram
`InvalidRequest`, `415` e `413`.

## Query repetida

```rust
let tags: Vec<String> = ctx.queries("tags")?;
```

Ausência é vetor vazio; valor inválido é `InvalidRequest`. Não parseie a URI à mão.

## Configuração antes do mount

```rust
use router_auy::authority::CsrfConfig;
use router_auy::prelude::*;

#[app]
fn app() -> Result<App, RouteError> {
    scope! {
        state: (),
        with: [
            with_canonical_origin("https://example.com"),
            with_authorizer(Arc::new(Auth)),
            with_auth_challenge("Bearer realm=\"api\""),
            with_csrf(CsrfConfig::new(secret_from_root, "__Host-session")),
        ],
        routes: [Create],
    }
}
```

O `finish()` recusa rota autenticada sem authorizer ou sem desafio, efeito consequente sem ledger,
HTML sem fonte de nonce, sessão/mutação autenticada sem CSRF e origem canônica ausente para rota
same-origin não segura. `Authorizer::decide` assíncrono devolve `Authorization` (mecanismo
`Session`/`Bearer`/`Capability` e contexto opaco); `Ctx::authorization()` lê o `Grant` selado e
`Ctx::authorization_context::<T>()` recupera o contexto. Para coleta de estado de auth/MFA, preserve
o corpo de formulário permitindo o campo `_csrf` via `CsrfConfig::with_field("_token")` alinhado
ao template.

## Middleware

```rust
use router_auy::prelude::*;

#[middleware]
async fn check(request: &mut Request) -> Result<(), RouteError> {
    let _ = request.headers();
    Ok(())
}

#[app(middleware = [check])]
fn app() -> Result<App, RouteError> {
    scope! { state: (), routes: [Search] }
}
```

Middleware não contorna origem, CSRF, `304`, timeout ou concorrência.

## Cache e documentos selados

`handler_cache` é opt-in para o handler ser dono de `ETag`/`Cache-Control`/`Content-Type`/
`Content-Length`. `Vary` participa do validador: `If-None-Match` de uma variante não pode dar `304`
em outra. `HEAD` executa o handler e descarta o corpo; `head_static` só para assets.

Com `handler_cache` e representação selada, use `asset.document_response(ctx.method(),
ctx.headers())` em vez de montar `ETag`/`304`/`HEAD` à mão.

## Storage, capabilities e conteúdo em stream

O router não implementa storage. Para upload assinado, declare capability pública e limites:

```rust
#[route(PUT, "/files/:token", "storage.upload", auth = public, effect = mutating,
        csrf = capability("URL assinada"), origins = ["https://app.example"],
        cors_allow_headers = ["content-type"], referrer_policy = no_referrer,
        corp = cross_origin, budget = (1_073_741_889, 1_024, 4))]
#[derive(Deserialize)]
struct UploadParams { token: String }
```

- `csrf = capability("motivo")`: sem cookie de sessão, `auth = public`, motivo escrito; `origins`
  opcional sem `Origin`, obrigatória quando o cliente manda `Origin`. O handler valida assinatura,
  escopo, expiração e replay; o router não é autoridade da capability.
- `csrf = stateless("motivo")`: rota pública sem cookie que **emite** ticket; dispensa CSRF e
  `Origin` ausente, mas mantém `Sec-Fetch-Site: cross-site` e allowlist de origem fechados.
- `RouteError::domain(status, ErrorEnvelope)`: erro de caso de uso com status e envelope canônico,
  sem `reproduce`/`hint` no HTTP.
- `Ctx::body_stream()` grava/varre em stream; ultrapassar `BUDGET.body_bytes` devolve
  `RouteError::BodyTooLarge` (`413`) e encerra o stream. Arquivo parcial não é publicado.
- O antivírus é porta do storage; o veredito é dado. `pending` não serve bytes; o router não tem
  `security.*` nem projeção paralela de aprovação.
- Download existente usa `evaluate_conditional_representation(method, headers, &etag, last_modified)`
  e `evaluate_range(headers, &etag, length)`; `ByteRange` monta `206` (
  `start()`/`end()`/`byte_len()`/`content_range(total)`) e `unsatisfiable_content_range(total)`
  monta `416`. Multi-faixa é ignorada; `If-Range` divergente devolve `200`.
- Conteúdo de usuário: `untrusted_file(bytes, detected, name)` em memória; para stream use
  `untrusted::Untrusted::new(detected).with_name(...).with_length(...).with_repr_digest(...)` e
  `response`/`apply_headers`/`headers`; `serve_untrusted_stream(body, detected, name, length, digest)`
  atalha o `200`. O digest é o da representação completa, inclusive em `206`/`304`/`416`.
- Cache longo só com `?v=` igual a `AssetVersion`; `AssetVersion::from_digest(&sha256)` evita
  recalcular no download e `asset::versioned_cache(version, uri)` libera o header imutável somente
  quando o valor casa. `handler_cache` com erro/redirect força `Cache-Control: no-store`.
- Em dúvida, leia [`docs/usage/storage.md`](docs/usage/storage.md); o pseudocódigo de portas de
  storage não faz parte da superfície pública.

## Assets imutáveis versionados

```rust
use router_auy::asset::Asset;

let css = Asset::new(&include_bytes!("site.css")[..], "text/css", None).expect("asset válido");
let href = css.versioned_url("/assets/site.css"); // ?v=<12 hex>
```

`Routes::assets` só libera `public, max-age=31536000, immutable` quando `?v=` casa com
`Asset::version()`; caso contrário responde `404`. `CachePlan::asset(version)` é o mesmo plano para
asset declarado; `CachePlan::public` sem versão para em 86400 s.

## Checklist de segurança

- Origem presente e não UTF-8 é negada; ausente mantém o default.
- `Authorization: Bearer` é sintaxe, não autoridade; só o `Grant` emitido pelo `Authorizer`
  decide. `AuthMechanism::Session` mantém CSRF; `Bearer`/`Capability` o dispensam.
- CSRF valida header ou campo de formulário configurado (corpo restaurado ao handler) depois de
  `auth` e antes da confirmação/efeito; `Sec-Fetch-Site`/CSRF usam o mecanismo verificado.
- Efeitos consequentes só depois de origem, CSRF, IP, orçamento e `ConfirmationLedger::decide_async`
  quando declarado; o ledger recebe `EffectRequest` com `grant`, headers e `confirmation`.
- Cookie só quando declarado em `cookie`/`cookies`, com `__Host-`, `Secure`, `HttpOnly`, `Path=/`
  e `SameSite`; `transient` limita `Max-Age`; `Max-Age=0` permite deleção; cookie fora da união
  declarada é recusado.
- `CspNonce` tem `Debug` redigido; não formate o nonce em log.
- Links e redirects são tipados e same-origin; não há construtor de URL livre.
- Assets e arquivos especiais vêm do manifesto fechado; nenhum path chega ao disco.
- Conteúdo de usuário só por `untrusted_file`/`Untrusted`/`serve_untrusted_stream`, com o tipo
  detectado nos bytes; HTML/SVG/JS não têm variante.
- CORS só por allowlist (`origins` + `cors_allow_headers`); preflight não reflete headers.
- Capability de upload não aceita cookie de sessão nem `auth = authenticated`; assinatura e
  replay são validados no handler/storage.
- `Referrer-Policy`/`CORP` de rota vencem handler e cobrem erro; `BodyStream` cobra bytes;
  range/condicional usam os helpers públicos, não cópia local.

## Verificação

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test --workspace --no-default-features --locked
./tools/verify.sh
```

Mudança em macro também roda `cargo test -p router-auy --all-features --test ui`; em política ou
adaptador, os testes de hardening. `pkg.check` e `pkg.dry_run` seguem `not_run` até publicar
`router-auy-macros`.

## Armadilhas

- Não portar snippets de `0.1.0` nem inventar `get_route!`, `route!`, `params!`.
- Não configurar depois do mount nem trocar middleware global por middleware de rota.
- Não esperar que rota pública pule headers de segurança.
- Não copiar `llms*.txt` para o código como contrato.
- Não publicar número de performance sem `docs/evidence/README.md`.
- Não escrever `?v=` à mão nem esperar revalidação quando a versão falta.

## Referências

`MODULE.md` · `USAGE.md` · `llms.txt` · `llms-full.txt` · `CHANGELOG.md` ·
`docs/adr/0004-superficie-v2-atributos.md` · `docs/adr/0006-hardening-das-referencias-externas.md` ·
`docs/adr/0007-validacao-declarativa-de-entrada-e-saida.md` ·
`docs/adr/0015-corpo-em-stream-e-decoder-extensivel.md` ·
`docs/adr/0016-superficie-de-consumo-sem-axum.md` ·
`docs/adr/0017-superficie-para-storage-e-capabilities.md` ·
`docs/adr/0018-autorizacao-assincrona-grant-e-cookies-de-auth.md` ·
`docs/usage/storage.md` · `docs/usage/agents.md` · `docs/usage/errors.md`
