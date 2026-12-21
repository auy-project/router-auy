# router-auy

[![crates.io](https://img.shields.io/crates/v/router-auy.svg)](https://crates.io/crates/router-auy) [![docs.rs](https://docs.rs/router-auy/badge.svg)](https://docs.rs/router-auy) [![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-2b3a42)](LICENSE-MIT) [![Rust](https://img.shields.io/badge/rust-1.92%2B-DEA584)](https://www.rust-lang.org/)

Roteamento seguro e tipado sobre `axum`: uma macro declara a operação, um `Ctx<R>` atende a requisição e o registry é fechado antes do efeito.

**Estado:** `0.2.0`, quebra total em relação a `0.1.0`, ainda não publicada. Nenhum upload ao crates.io foi feito nesta sessão.

## Instalação

```toml
[dependencies]
router-auy = "0.2.0"
axum = "0.8"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

Features padrão: `axum-adapter` e `serve`; o contrato puro compila com `--no-default-features`.
O consumidor declara apenas `router-auy`: `router-auy-macros` é o companion interno que contém parser/codegen e é reexportado pela superfície.

## Uso mínimo

```rust
use router_auy::prelude::*;

#[route(GET, "/busca", "site.search", auth = public)]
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

Exemplo executável: [`crates/router-auy/examples/minimal.rs`](crates/router-auy/examples/minimal.rs).

## Cache de assets

`AssetVersion` é gerado pelo `router-auy` a partir do SHA-256 do conteúdo:

```rust
use router_auy::asset::Asset;

let css = Asset::new(include_bytes!("site.css"), "text/css", None).expect("asset válido");
let url = css.versioned_url("/V2/assets/site.css"); // ?v=<prefixo sha256>
```

Sem `AssetVersion`, o teto é 86400 s (1 dia). Com hash canônico, o router permite o preset típico de 1 ano imutável: `CachePlan::asset(version)` e `ASSET_CACHE` emitem `public, max-age=31536000, immutable`. A URL precisa trazer `?v=` exatamente igual a `css.version()`; sem versão ou com valor divergente o asset responde `404`, sem rebaixamento silencioso. A macro só emite prazo curto.

## Corpo e uploads

`Ctx::body_stream()` entrega os frames do corpo sem carregar a representação inteira em memória.
Para `multipart/form-data`, habilite a feature `multipart`, implemente `FromMultipart` e declare
`body_decoder = router_auy::multipart::decode::<T>` na rota. Para arquivos grandes, use `field.chunk()` e declare `budget`: o limite efetivo é `BUDGET.body_bytes`, não os 2 MB do axum. O decoder padrão (JSON/urlencoded) e as demais rotas não mudam. Detalhes em [`USAGE.md`](USAGE.md).

## Documentação

- [`MODULE.md`](MODULE.md) — contrato; [`USAGE.md`](USAGE.md) — guia de uso.
- [`SKILL.md`](SKILL.md), [`llms.txt`](llms.txt) e [`llms-full.txt`](llms-full.txt) — material para agentes.
- [`CHANGELOG.md`](CHANGELOG.md) — histórico; [`docs/README.md`](docs/README.md) — mapa da documentação.

## Verificação

```sh
./tools/verify.sh
cargo test --workspace --all-features --locked
cargo test --workspace --no-default-features --locked
```

`./tools/verify.sh --json` imprime o catálogo de gates. `--strict` encerra `false` enquanto houver `not_run`: não é selo de pronto.

## Licença

MIT OR Apache-2.0 — [`LICENSE-MIT`](LICENSE-MIT) e [`LICENSE-APACHE`](LICENSE-APACHE).
