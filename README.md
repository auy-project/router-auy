# router-auy

[![crates.io](https://img.shields.io/crates/v/router-auy.svg)](https://crates.io/crates/router-auy) [![docs.rs](https://docs.rs/router-auy/badge.svg)](https://docs.rs/router-auy) [![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-2b3a42)](LICENSE-MIT) [![Rust](https://img.shields.io/badge/rust-1.92%2B-DEA584)](https://www.rust-lang.org/)

Roteamento seguro e tipado sobre `axum`: uma macro declara a operação, `Ctx<R>` atende a
requisição e o registry é fechado antes do efeito. Nenhum texto de request escolhe verbo, destino
ou autoridade.

`0.2.1` está publicada no crates.io; esta árvore é `0.3.0` (preparada, publicação pendente). A
superfície é `#[route]`, `#[middleware]`, `#[app]` e `scope!`; Rust 1.92+, edition 2024.

## Instalar

```toml
[dependencies]
router-auy = "0.3.0"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

Features padrão: `axum-adapter` e `serve`. `multipart` é opt-in e `--no-default-features` mantém
só o contrato. O consumidor declara apenas `router-auy`: `router-auy-macros` é o companion interno
com parser/codegen, reexportado pela superfície.

Para a versão `0.2.1` use `router-auy = "0.2.1"`; a `0.3.0` troca o comportamento do preflight CORS
(exige allowlist em vez de refletir headers) e adiciona a superfície de storage descrita abaixo.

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

`#[app]` chama `finish()`: o registry só sobe fechado e validado. O handler usa a superfície do
router: `response::{empty, text, html}` constroem respostas `200` sobre `Response<Body>`, estado do
app se lê com `ctx.state::<S>()`, headers com `ctx.header("name")` e saída tipada continua via
`output = T` e `Project`. Exemplo executável em
[`crates/router-auy/examples/minimal.rs`](crates/router-auy/examples/minimal.rs).

## O que a superfície garante

- Operação nomeada (`module.operation`) e path de sintaxe fechada; nenhum texto de request escolhe
  verbo, destino ou autoridade.
- `auth` autenticado por default; origem, CSRF, IP, rate limit e orçamento antes do handler;
  autoridade é decisão por requisição.
- `body`, `query` e `output` declarados: entrada decodificada uma vez antes do efeito e saída
  projetada por `Project`.
- Middleware, cache condicional, CSP, cookie, CORS e headers canônicos derivados da política da
  rota; `CORP`/`Referrer-Policy` podem ser declarados por rota e vencem o handler.
- Assets, arquivos especiais e `/sw.js` saem de manifesto fechado; conteúdo de usuário só por
  `untrusted_file`/`Untrusted`/`serve_untrusted_stream`.
- `Surface` projeta o mesmo registry em tools, formulários WebMCP e eventos AG-UI.

## Superfície para `storage` (`0.3.0`)

O router não conhece disco, S3, assinatura de URL nem antivírus; ele entrega as peças que o módulo
`storage` compõe:

| Necessidade do storage | Superfície do router |
|---|---|
| upload por URL assinada sem sessão | `csrf = capability("motivo")` (`CsrfRoute::Capability`), `auth = public` |
| política fechada na URL assinada | `referrer_policy = no_referrer`, `corp = cross_origin` por rota |
| preflight sem refletir headers | `cors_allow_headers = [...]` / `OriginPolicy::with_allowed_headers` |
| upload grande sem bufferizar | `Ctx::body_stream()` com `BUDGET.body_bytes` cobrado por frame (`BodyTooLarge`/`413`) |
| download condicional/range | `evaluate_conditional_representation`, `evaluate_range`, `ByteRange`, `RangeDecision`, `unsatisfiable_content_range` |
| entrega de conteúdo não confiável | `untrusted_file`, `Untrusted`, `serve_untrusted_stream`; digest do upload sem recalcular |
| cache longo content-addressed | `AssetVersion::from_digest`, `asset::versioned_cache`, `asset::ASSET_CACHE` |
| erro não cacheável com `handler_cache` | resposta de erro/redirect sai com `Cache-Control: no-store` |

O guia de integração — com exemplos, fronteira de confiança, antivírus, HTML/SVG/JS fora da
allowlist e checklist — está em [`docs/usage/storage.md`](docs/usage/storage.md). A decisão está
na [ADR 0017](docs/adr/0017-superficie-para-storage-e-capabilities.md).

## Documentação

- [`USAGE.md`](USAGE.md) — guia por tarefa, com a superfície atual.
- [`docs/usage/storage.md`](docs/usage/storage.md) — storage, capabilities, stream, range e untrusted.
- [`docs/usage/agents.md`](docs/usage/agents.md) e [`docs/usage/errors.md`](docs/usage/errors.md) —
  projeção de agentes e erros/status.
- [`MODULE.md`](MODULE.md) — contrato, invariantes e comandos.
- [`SKILL.md`](SKILL.md), [`llms.txt`](llms.txt) e [`llms-full.txt`](llms-full.txt) — material para agentes.
- [`docs/README.md`](docs/README.md) — mapa da documentação; [`CHANGELOG.md`](CHANGELOG.md) — histórico.

## Verificação

```sh
./tools/verify.sh
./tools/verify.sh --json
```

`--strict` encerra `false` enquanto houver `not_run`: não é selo de pronto.

## Licença

MIT OR Apache-2.0 — [`LICENSE-MIT`](LICENSE-MIT) e [`LICENSE-APACHE`](LICENSE-APACHE).
