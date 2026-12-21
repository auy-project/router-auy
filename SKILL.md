---
name: router-auy
description: >
  Declare typed, closed HTTP routes over axum with router-auy: v2 macros,
  closed path syntax, declarative body/query/output, authority before effect,
  budgeted middleware, deterministic error envelopes, and canonical asset versions.
  Load when writing, reviewing, or migrating router-auy code.
category: rust
version: "0.2.0"
tags: [rust, axum, routing, cache, assets]
license: "MIT OR Apache-2.0"
---

# router-auy — correct usage skill

Use this skill when writing, reviewing, or migrating Rust code that declares routes with `router-auy`. The target is code that compiles against the real 0.2.0 API and preserves the crate's closed-manifest security model.

## Source of authority

`MODULE.md` is the contract. `llms.txt` and `llms-full.txt` are derived agent material; this skill is authored but never normative. In a conflict, `MODULE.md` and rustdoc win. The only readiness signal is `./tools/verify.sh`; `--json` prints the gate catalog and `--strict` turns `not_run` into failure by design.

Version `0.2.0` is unpublished and breaking. `get_route!`, `route!`, `params!`, `mount` and `mount_raw` do not exist. Do not port 0.1.0 snippets.
Declare only `router-auy` in consumer manifests; `router-auy-macros` is the internal companion holding parser/codegen and is reexported by the surface.

## Goals

- Declare each operation with `#[route]`, assemble it with `scope!`, and close it with `#[app]`.
- Keep `Ctx<R>` as the only handler argument and `RouteResult` as the assembly signature.
- Use closed path syntax: literals plus `:name`/`{name}` captures only.
- Declare typed `body`, `query` and `output` so decoding and projection happen before effects and responses.
- Keep authority, CSRF, canonical headers and budgets outside caller opt-out.
- Place configuration in `with:` before any `mount`, and middleware in the declared order.
- Verify with the crate's tests, UI fixtures, clippy, and `verify.sh`.
- Keep every editable file at or under 500 lines, tests and docs included; `tools/check-file-length.sh` is the `size.file_length` gate.
- Use `csp = inline` only for an operation whose inline script changes too often to hash; it drops nonce and hash from `script-src` and is never a default.
- Generate `AssetVersion` with `AssetVersion::from_bytes`/`Asset::new` in the router; never hand-write `?v=`. Without it the cap is 86400 s; with it the router allows the canonical one-year immutable plan (`public, max-age=31536000, immutable`). A divergent asset URL is a `404`, not a silent downgrade.
- Use `Ctx::body_stream()` to consume the body as frames without buffering; for `multipart/form-data`, enable the `multipart` feature, implement `FromMultipart`, stream file fields with `field.chunk()`, map field errors with `router_auy::multipart::field_error`, and declare `body_decoder = router_auy::multipart::decode::<T>` plus a `budget` large enough for the upload (effective cap is `BUDGET.body_bytes`, not axum's 2 MB). Never use `mount_raw` as the upload surface.

## Non-goals

Do not use `router-auy` as, or pretend it is:

- a second router, web framework, HTTP runtime, or session store;
- a replacement for `axum`, `tower`, or the consumer's composition root;
- a URL builder that accepts caller-chosen destinations, `javascript:`, `data:`, or arbitrary paths;
- a global authorization layer decided by registration order;
- an HTML renderer, CSS engine, sanitizer, or `IntoResponse` parallel surface;
- a DSL for optional, regex, catch-all, or fragment path segments;
- a reason to add a second error envelope or raw `Response` sink.

## Hard constraints

1. `#[route]` takes `METHOD`, `PATH` and `OP` (`module.operation`). The handler is inferred from the last `OP` segment unless `handler = path` is explicit.
2. Path syntax is closed: `/items/:id`, `/items/{id}` and `/items/:id/comment/:commentId` are valid. `/a/:id?`, `/a/**`, regex, `?`, `#`, duplicate captures and more than 26 captures fail to compile.
3. `auth` defaults to `Authenticated`; `effect` is derived from the method. `auth = public` and `effect = consequential` are explicit declarations, not switches that disable CSRF or headers.
4. `scope! { state: S, with: [...], routes: [...] }` applies builder configuration before any mount. Configuration after mount is `UnsafeManifest`.
5. `RouteSpec::Params`, `Query`, `Body` and `Output` are required associated types. Manual impls must write `type Query = ();` even when no query is declared.
6. Typed input is read through `ctx.decoded_body()`, `ctx.decoded_query()`, `ctx.params()`, `ctx.queries(name)` and `ctx.extension::<T>()`. There is no `parts_mut` and no mutable extension map.
7. Middleware runs after origin/IP/CSRF and the `304` shortcut, under the route's `TIMEOUT` and `max_concurrent`, before the handler.
8. `#[app(middleware = [...])]` is global. `#[route(..., middleware = [...])]` is per route. A qualified path such as `auth::check` calls `auth::__router_auy_middleware_check`.
9. The HTTP error envelope contains `code`, `message` and optional `retryable`; it never exposes `reproduce`, boot hints or the raw request path.
10. `Project` is the only output adapter. Do not return an unprojected DTO when `output = T` is declared.
11. If an API name is uncertain, read `src/lib.rs`, `src/contract.rs`, `src/adapter.rs`, `tests/v2_surface.rs` and the matching `docs/usage/` page. Never invent a helper.
12. Response-policy options belong in `#[route]`: `last_modified`, `handler_cache`, `head_static`, `content_type`, `vary`, `cookie = session("name")`, `form_method`, `preload`, `indexable` and `csp = strict|same_origin|CAMINHO`. Use `same_origin` for HTML whose scripts are same-origin with SRI; it omits `strict-dynamic` and allows inline style attributes. A path to a `Csp` constant is allowed for page-specific hashes. Do not add a manual `RouteSpec` just to set a constant the macro can emit.
13. App state is read with `ctx.extension::<State<S>>()`. Do not add a parallel extractor or a global site singleton.
14. `Forwarded` is read before legacy `X-Forwarded-For`, right to left, only behind a trusted proxy. Never trust `X-Forwarded-Host`/`Proto`; the canonical origin is configuration.
15. CORS comes from `OriginPolicy`: `with_credentials()` and `with_readable_headers()` (macro: `cors_credentials`, `cors_expose`). A preflight for an unregistered method keeps `204` and `Allow` but grants no origin.
16. Consumer-owned headers go through `Routes::with_response_headers([...])` before mount. Invalid pairs or attempts to change the security baseline fail at boot; `entry().or_insert()` preserves handler and policy values. `Repr-Digest` is derived, never supplied by the caller.
17. `CachePlan` fields are `pub(crate)`; `CachePlan::public` caps at 86400 s without a hash. `CachePlan::asset(AssetVersion)` is the canonical one-year immutable plan and `#[route(cache = public(...))]` emits `compile_error!` above 86400 s. The macro never emits long cache; mounted assets get it through `Asset::versioned_url()` with the exact `AssetVersion`.

## Decision tree

### Minimal public GET

Use `#[route]` and `#[app]`; `scope!` closes the registry.

```rust
use router_auy::prelude::*;

#[route(GET, "/busca", "site.search", handler = search, auth = public)]
#[derive(Deserialize)]
struct Search;

async fn search(_: Ctx<Search>) -> RouteResult {
    Ok(axum::response::Response::new(axum::body::Body::empty()))
}

#[app]
fn app() -> Result<App, RouteError> {
    scope! { state: (), routes: [Search] }
}
```

Every route is reachable; an unknown operation returns `unmatched.operation` with the valid options, never a default action.

### Typed path captures

Declare one field per capture. The macro renames camelCase captures such as `:commentId` to `comment_id`.

```rust
#[route(GET, "/entry/:id/comment/:commentId", "comment.show", handler = show, auth = public)]
#[derive(Deserialize)]
struct Comment {
    id: u64,
    comment_id: u64,
}

async fn show(ctx: Ctx<Comment>) -> RouteResult {
    let params = ctx.params();
    let Ok(body) = axum::response::Response::builder()
        .body(axum::body::Body::from(format!("{}:{}", params.id, params.comment_id)))
    else {
        return Err(RouteError::InvalidRequest { reason: "cannot build response" });
    };
    Ok(body)
}
```

### Declared body, query and output

Use `body = T`, `query = Q` and `output = T`. The adapter decodes once before the handler and projects the returned value.

```rust
use router_auy::contract::Project;
use router_auy::prelude::*;

#[derive(Deserialize)]
struct CreateBody { value: u32 }

#[derive(Deserialize)]
struct Filter { page: Option<u32> }

struct ItemView { value: u32 }

impl Project for ItemView {
    type Body = axum::body::Body;
    fn project(self) -> axum::response::Response<axum::body::Body> {
        axum::response::Response::new(axum::body::Body::from(self.value.to_string()))
    }
}

#[route(
    POST,
    "/items",
    "items.create",
    handler = create,
    auth = public,
    effect = mutating,
    body = CreateBody,
    query = Filter,
    output = ItemView
)]
#[derive(Deserialize)]
struct Create;

async fn create(ctx: Ctx<Create>) -> RouteResult<ItemView> {
    let body = ctx.decoded_body().ok_or(RouteError::InvalidRequest { reason: "missing body" })?;
    let _page = ctx.decoded_query().and_then(|query| query.page);
    Ok(ItemView { value: body.value })
}
```

Invalid JSON, wrong media type and oversized bodies never reach the handler: they map to `InvalidRequest`, `415` and `413` respectively.

### Repeated query values

Use `ctx.queries(name)`; absence is an empty vector. Do not parse the URI by hand.

```rust
let tags: Vec<String> = ctx.queries("tags")?;
```

### Configuration before mount

Use `with:` for authority and policy. A mutating route needs a canonical origin.

```rust
use router_auy::authority::CsrfConfig;
use router_auy::prelude::*;

#[app]
fn app() -> Result<App, RouteError> {
    scope! {
        state: (),
        with: [
            with_canonical_origin("https://example.com"),
            with_csrf(CsrfConfig::new(secret_from_root, "__Host-session")),
        ],
        routes: [Create],
    }
}
```

### Middleware

Declare the wrapper with `#[middleware]`, then attach it globally or per route.

```rust
use axum::extract::Request;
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

For a wrapper in another module use `middleware = [auth::check]`; the macro resolves it as `auth::__router_auy_middleware_check`. Middleware cannot bypass origin, CSRF, or the `304` shortcut.

### Cache and conditional requests

`HANDLER_CACHE` is the opt-in for handler-owned `ETag`/`Cache-Control`/`Content-Type`/`Content-Length`. `Vary` participates in the validator: a `If-None-Match` from one variant must not produce `304` for another. `HEAD` executes the handler and drops the body by default; `HEAD_STATIC` is for assets only.

When the representation is a sealed `Asset`, call `asset.document_response(ctx.method(), ctx.headers())` instead of hand-building `ETag`/`304`/`HEAD`. It covers all precondition headers and emits `Repr-Digest`; mounted assets keep immutable cache only with the exact `?v=` from `Asset::versioned_url()`.

### Versioned immutable assets

`AssetVersion` is produced once by the router from the content digest. Use it to rewrite every local URL; do not write the prefix yourself.

```rust
use router_auy::asset::Asset;

let css = Asset::new(include_bytes!("site.css"), "text/css", None).expect("asset válido");
let href = css.versioned_url("/V2/assets/site.css"); // ?v=<12 hex>
```

`Routes::assets` serves `ASSET_CACHE` (`public, max-age=31536000, immutable`) when `?v=` equals `asset.version()`; otherwise the request is `404`. `CachePlan::asset(version)` is the same one-year plan for declared assets; `CachePlan::public` without a version is limited to 86400 s, and the macro rejects longer declarations at expansion time.

## Security checklist

- Origin present but non-UTF-8 is denied; an absent origin keeps the policy default.
- `Authorization: Bearer` is syntax, not authority. Only an authorizer decision changes the CSRF requirement.
- Effects run only after origin, CSRF, IP policy, budget, and (when declared) confirmation ledger.
- Cookies are emitted only when declared, with `__Host-`, `Secure`, `HttpOnly`, `Path=/`, and `SameSite`.
- `CspNonce` debug output is redacted; do not format it into logs.
- Links and redirects are typed and same-origin; there is no free URL constructor.
- Assets and special files come from the closed manifest; no path reaches the disk.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test --workspace --no-default-features --locked
./tools/verify.sh
```

A change to macros also runs `cargo test -p router-auy --all-features --test ui`. A change to policy or adapter runs the hardening tests. `pkg.check` and `pkg.dry_run` remain `not_run` until `router-auy-macros` is on the registry; publish it before `router-auy`.

## Traps

- Do not write `RouteSpec` impls by hand unless needed; when you do, include `type Query = ();`.
- Do not assume `#[app(middleware = [...])]` and route middleware are interchangeable.
- Do not configure after mount, and do not expect a public route to skip security headers.
- Do not copy `llms*.txt` into source code as contract text.
- Do not publish performance numbers without `docs/evidence/README.md`.
- Do not hand-write `?v=` or expect a missing version to downgrade to revalidation: it is a `404`.

## References

`MODULE.md` · `llms.txt` · `llms-full.txt` · `USAGE.md` · `CHANGELOG.md` · `docs/usage/README.md` · `docs/adr/0004-superficie-v2-atributos.md` · `docs/adr/0006-hardening-das-referencias-externas.md` · `docs/adr/0007-validacao-declarativa-de-entrada-e-saida.md`
