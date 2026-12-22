# router-auy

[![crates.io](https://img.shields.io/crates/v/router-auy.svg)](https://crates.io/crates/router-auy) [![docs.rs](https://docs.rs/router-auy/badge.svg)](https://docs.rs/router-auy) [![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-2b3a42)](LICENSE-MIT) [![Rust](https://img.shields.io/badge/rust-1.92%2B-DEA584)](https://www.rust-lang.org/)

Roteamento seguro e tipado sobre `axum`: a macro declara a operação, `Ctx<R>` atende a requisição e o registry é fechado antes do efeito. Nenhum texto de request escolhe verbo, destino ou autoridade.

`0.2.0`, `0.2.1`, `0.3.0` e `0.4.0` estão publicados no crates.io; esta árvore é `0.5.0` (tag `v0.5.0`, upload pelo job de tag do CI). A superfície é `#[route]`, `#[middleware]`, `#[app]` e `scope!`; Rust 1.92+, edition 2024.

## Instalar

```toml
[dependencies]
router-auy = "0.5.0"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

Features padrão: `axum-adapter` e `serve`; `multipart` é opt-in e `--no-default-features` mantém só o contrato. Declare apenas `router-auy`; `router-auy-macros` é companion interno reexportado.

## Uso mínimo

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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    app()?.serve(listener).await?;
    Ok(())
}
```

`#[app]` chama `finish()` e sobe o registry validado. Use `response::{empty, text, html}`, `ctx.state::<S>()`, `ctx.header("name")` e `output = T` + `Project`. Exemplo executável em [`crates/router-auy/examples/minimal.rs`](https://github.com/auy-project/router-auy/blob/main/crates/router-auy/examples/minimal.rs).

## Garantias e documentação

- Operação nomeada e path fechado; autoridade, CSRF, origem, IP, orçamento, cache e headers são derivados da política da rota e checados antes do handler.
- `auth`, `csrf = exempt|capability|stateless`, `cookies`, `referrer_policy`/`corp` por rota e `Surface` para agentes (tools, WebMCP e eventos AG-UI) vivem no mesmo registry fechado.
- Storage, URL assinada e stream usam `csrf = capability`, `Ctx::body_stream()`, `untrusted::*` e os helpers condicionais/range de `policy`; o router não conhece disco nem S3.
- Guia de uso: [`USAGE.md`](https://github.com/auy-project/router-auy/blob/main/USAGE.md) · storage: [`docs/usage/storage.md`](https://github.com/auy-project/router-auy/blob/main/docs/usage/storage.md) · contrato: [`MODULE.md`](https://github.com/auy-project/router-auy/blob/main/MODULE.md).
- Histórico: [`CHANGELOG.md`](https://github.com/auy-project/router-auy/blob/main/CHANGELOG.md) · decisões: [`docs/adr/`](https://github.com/auy-project/router-auy/tree/main/docs/adr) · agentes: [`SKILL.md`](https://github.com/auy-project/router-auy/blob/main/SKILL.md).

## Verificação

```sh
./tools/verify.sh
```

`--strict` encerra `false` enquanto houver `not_run`: não é selo de pronto. Licença MIT OR Apache-2.0 — [`LICENSE-MIT`](https://github.com/auy-project/router-auy/blob/main/LICENSE-MIT) e [`LICENSE-APACHE`](https://github.com/auy-project/router-auy/blob/main/LICENSE-APACHE).
