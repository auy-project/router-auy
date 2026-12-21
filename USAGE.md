# router-auy — guia de uso

`router-auy` é uma superfície tipada sobre `axum`: a macro declara a operação, o `Ctx<R>` atende a requisição e o registry é fechado antes do efeito. A versão `0.2.0` ainda não foi publicada e quebra total com `0.1.0`.

## Quando usar

- Para expor operações nomeadas (`module.operation`) como rotas HTTP com política declarada.
- Para manter autoridade, CSRF, cache, orçamento e headers fora do código do handler.
- Para validar corpo e query uma vez, antes de qualquer efeito.
- Para servir assets, arquivos especiais e redirects a partir de um manifesto fechado.

Não use para criar um roteador próprio, substituir `axum`/`tower`, aceitar URL livre, autorizar por ordem de registro ou renderizar HTML.

## Instalação

```toml
[dependencies]
router-auy = "0.2.0"
axum = "0.8"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

Features padrão: `axum-adapter` e `serve`. Com `--no-default-features`, o contrato puro compila sem adaptador, macros, `Ctx` ou `serve`.
O consumidor declara apenas `router-auy`: `router-auy-macros` é o companion interno com o parser/codegen, reexportado pela superfície.
Para `multipart/form-data`, habilite explicitamente a feature: `router-auy = { version = "0.2.0", features = ["multipart"] }`.

## Caminho correto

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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    app()?.serve(listener).await?;
    Ok(())
}
```

Exemplo executável: [`crates/router-auy/examples/minimal.rs`](crates/router-auy/examples/minimal.rs).

## Regras que valem no uso

- `#[route]` exige `METHOD` e traduz `:id` para `{id}` no `matchit`. Path é sintaxe fechada: literais e capturas `:name`/`{name}`; `?`, regex, catch-all, `?`/`#`, captura duplicada e mais de 26 capturas não compilam.
- `auth` default é autenticado; `effect` é derivado do método. `auth = public` e `effect = consequential` são explícitos e não desligam CSRF nem headers canônicos.
- `scope! { state, with: [...], routes: [...] }` aplica configuração (`with_canonical_origin`, CSRF, limites, authorizer, middleware) antes de qualquer `mount`. Configurar depois é `UnsafeManifest`.
- `scope!` prova duplicidade de método+path e de operação em compile time; `finish()` valida o registry e devolve `Result<App, RouteError>`.
- `#[middleware]` roda depois de origem/IP/CSRF e da decisão `304`, sob `TIMEOUT` e `max_concurrent`. Global: `#[app(middleware = [...])]`; por rota: `#[route(..., middleware = [...])]`. `auth::check` resolve para `auth::__router_auy_middleware_check`.
- `#[route(..., body = T, query = Q, output = T)]` decodifica entrada antes do handler e projeta a saída com `Project`. `RouteSpec::Query` é obrigatório até associated type defaults serem estáveis; impls manuais usam `type Query = ();`.
- Leitura tipada: `ctx.params()`, `ctx.queries("tags")`, `ctx.headers()`, `ctx.extension::<T>()`, `ctx.extension::<State<S>>()`, `ctx.decoded_query()` e `ctx.decoded_body()`.
- Corpo acima do limite retorna `413`; mídia não suportada retorna `415`; sintaxe inválida retorna `InvalidRequest`. Envelope HTTP não expõe `reproduce`, hints de boot nem path cru.
- `Ctx::body_stream()` devolve os frames do corpo sem bufferizar a representação; consome o `Ctx` e herda o limite de bytes de `RouteSpec::BUDGET` (default 1 MB). Esse mesmo limite vale para `ctx.bytes()`, para a decodificação padrão e para multipart — não os 2 MB do axum.
- `#[route(..., body = T, body_decoder = path)]` substitui o decoder padrão JSON/urlencoded por uma função sua; o decoder recebe cabeça, stream e o limite de `BUDGET`, aplicado pelo adaptador antes da extração. Não usar `mount_raw` para isso.
- ETag considera `Vary` e os valores atuais desses headers; `HANDLER_CACHE` emite os headers de representação pelo handler.
- `HEAD` executa o handler e descarta o corpo por default; `OPTIONS`/`Allow` e links internos derivam do registry.
- `App` é um `Service<Request>`; `App::serve` é conveniência sobre ele. `mount`/`mount_raw` são costuras internas da macro.
- `client_ip` lê `Forwarded` antes de `X-Forwarded-For`, da direita para a esquerda, só atrás de proxy confiável. `X-Forwarded-Host`/`Proto` nunca entram; origem é `with_canonical_origin`.
- Assets e `untrusted_file` emitem `Repr-Digest: sha-256=:<base64>:` da representação completa; em `206` o digest não é do range.
- Cache imutável ou acima de 1 dia exige `AssetVersion` gerado pelo router; `CachePlan::public` acima de 86400 s não compila e URL de asset sem `?v=` exato recebe `404`. Detalhes em "Cache de assets versionados".
- CORS é declarado: `cors_credentials = bool` e `cors_expose = ["header", ...]`; preflight não devolve `Access-Control-Allow-Origin` para método não registrado.

## Corpo em stream e multipart

Para uploads, habilite a feature `multipart` e implemente `FromMultipart` no tipo do corpo. O
stream chega campo a campo; arquivos podem ir direto para o storage, sem passar pelo buffer do
router:

Para arquivos grandes, declare `budget` e use `field.chunk()`: o teto é o da rota, não o default de 2 MB do axum. Cada `Field` é um stream; grave cada chunk no storage em vez de chamar `field.bytes()` ou `field.text()`.

```rust
use router_auy::multipart::{decode, FromMultipart, MultipartStream};
use router_auy::prelude::*;

#[derive(Debug, serde::Deserialize)]
struct Upload { title: String }

impl FromMultipart for Upload {
    fn from_multipart(mut stream: MultipartStream)
        -> router_auy::contract::BodyFuture<Self>
    {
        Box::pin(async move {
            let mut title = String::new();
            while let Some(field) = stream.next_field().await.map_err(|_| RouteError::InvalidRequest {
                reason: "multipart inválido",
            })? {
                if field.name() == Some("title") {
                    title = field.text().await.map_err(|_| RouteError::InvalidRequest {
                        reason: "multipart inválido",
                    })?;
                }
            }
            Ok(Self { title })
        })
    }
}

#[route(POST, "/upload", "cms.media.create", body = Upload,
        body_decoder = decode::<Upload>, effect = mutating)]
struct UploadParams;
```

`Ctx::body_stream()` é a saída pública para consumir o corpo cru em frames; o limite de bytes
vem do orçamento da rota. `TextFields` cobre formulários só com campos de texto.

O exemplo acima lê só campos de texto. Para um arquivo grande, o padrão é `field.chunk()`:

```rust
use router_auy::multipart::field_error;

#[derive(serde::Deserialize)]
struct FileSize { bytes: usize }

impl FromMultipart for FileSize {
    fn from_multipart(mut stream: MultipartStream) -> router_auy::contract::BodyFuture<Self> {
        Box::pin(async move {
            let mut bytes = 0usize;
            while let Some(mut field) = stream.next_field().await.map_err(field_error)? {
                while let Some(chunk) = field.chunk().await.map_err(field_error)? {
                    bytes += chunk.len();
                }
            }
            Ok(Self { bytes })
        })
    }
}

#[route(POST, "/file", "cms.media.file", body = FileSize,
        body_decoder = decode::<FileSize>,
        budget = (1_073_741_824 + 65_536, 1_024, 4), effect = mutating)]
struct FileParams;
```

O limite é `RouteSpec::BUDGET.body_bytes`: o adaptador aplica `DefaultBodyLimit::max(limit)` antes da extração, então o teto não é os 2 MB do axum. Acima do limite a resposta é `413`; `router_auy::multipart::field_error` reconhece `LengthLimitError` mesmo depois de camadas de `Limited`. `TextFields` continua sendo só para formulários de texto, pois lê cada campo inteiro.

## Cache de assets versionados

O hash não é do consumidor. O `router-auy` calcula o SHA-256 uma vez em `Asset::new` e expõe `AssetVersion`; ao montar o HTML, gere a URL com `Asset::versioned_url()`:

```rust
use router_auy::asset::Asset;

let css = Asset::new(include_bytes!("site.css"), "text/css", None).expect("asset válido");
let href = css.versioned_url("/V2/assets/site.css");
// href: "/V2/assets/site.css?v=<12 hex do SHA-256>"
```

`Routes::assets` só libera `Cache-Control: public, max-age=31536000, immutable` quando `?v=` casa com `Asset::version()`; URL ausente ou divergente responde `404`. Não existe fallback que troque `immutable` por revalidação.

`CachePlan::public`, sem hash, aceita no máximo `86400 s` (1 dia). Com `AssetVersion` gerado pelo router, o preset canônico é `CachePlan::asset(version)`: `public, max-age=31536000, immutable` (1 ano). `CachePlan::versioned(duration, AssetVersion)` cobre outros prazos longos com revalidação. A macro só emite prazo curto e `RouteSpec::CACHE` é const, então esse plano vive no asset montado, não em `#[route(cache = ...)]`.

## Política de resposta na macro

`#[route]` também declara a política de resposta, sem `impl RouteSpec` manual:

```rust
#[route(
    GET,
    "/health",
    "lab.health",
    auth = public,
    cache = public(60, "fire-test-1"),
    last_modified = 1_700_000_000,
    vary = ["accept-encoding"]
)]
#[derive(Deserialize)]
struct Health;
```

Opções aditivas: `handler_cache = bool`, `head_static = bool`, `content_type = "type"`,
`cookie = session("name")`, `form_method = ignore|put|put_patch|put_patch_delete`,
`preload = ["path", ...]`, `indexable = bool` e `csp = strict|same_origin|inline|CAMINHO`. O estado entra
em `scope! { state: S, ... }` e é lido por `ctx.extension::<State<S>>()`. `same_origin` usa
`Csp::STATIC`, com `script-src 'self' 'nonce-{nonce}'` sem `strict-dynamic` e
`style-src 'self' 'unsafe-inline'` para scripts legados que escrevem atributos `style`. `inline`
usa `Csp::INLINE`: `script-src 'self' 'unsafe-inline'` sem nonce nem hash de script, para widgets
cujo código inline muda com frequência; é opção por rota, nunca default. Um `CAMINHO` para uma
constante `Csp` permite hashes ou origens adicionais. `CONTENT_LENGTH`, `CSRF` de rota e
`SPECULATION_RULES` seguem fora da macro; ADRs [0008](docs/adr/0008-opcoes-de-politica-de-resposta-na-macro.md)
e [0013](docs/adr/0013-csp-inline-sob-demanda.md) registram os limites.

## Headers de responsabilidade do consumidor

Use `Routes::with_response_headers([...])` antes de qualquer `mount` para defaults globais
como `Accept-CH`, `COEP`, `Reporting-Endpoints`, `Server-Timing` ou `X-Robots-Tag`:

```rust
let routes = Routes::new(())
    .with_response_headers([("x-robots-tag", "none")])
    .mount(handler);
```

Nomes e valores são validados no `finish()`; baseline (`X-Content-Type-Options`, CSP, CORP/COOP,
HSTS, `Permissions-Policy`, etc.) é imutável e tentar alterá-lo devolve `UnsafeManifest`. Defaults
usam `entry().or_insert()`: header já presente na resposta vence. O outro caminho é o handler
devolver `Response` com seus próprios headers; com `HANDLER_CACHE`, `Cache-Control`, `ETag`,
`Content-Type`, `Content-Length` e `CSP` pertencem ao handler. ADR
[0009](docs/adr/0009-cabecalhos-de-proxy-cors-digest-e-consumidor.md).

## Documentos selados com `HANDLER_CACHE`

Quando a identidade da resposta vem de um manifesto, o handler pode devolver o documento selado
sem reimplementar requisição condicional:

```rust
async fn home(ctx: Ctx<HomeParams>) -> RouteResult {
    let site = ctx.extension::<State<Arc<Site>>>().expect("estado");
    Ok(site.index.document_response(ctx.method(), ctx.headers()))
}
```

O helper deriva `200`, `304` ou `412` de `If-Match`, `If-None-Match`, `If-Modified-Since` e
`If-Unmodified-Since`, devolve corpo vazio em `HEAD` e emite `ETag`, `Repr-Digest`,
`Content-Type`, `Content-Length` e `Cache-Control: public, no-cache`. Assets montados seguem com
cache imutável e não usam essa rota. ADR
[0010](docs/adr/0010-documentos-selados-em-handler-cache.md).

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

## Invariantes verificadas

`route.registry.closed` · `route.link.internal_only` · `route.headers.canonical` · `route.authority.before_effect` · `route.conditional.before_use_case` · `route.head.equivalent` · `asset.manifest.exact` · `asset.cache.immutable` · `asset.range.single` · `route.origin.fail_closed` · `route.bearer.verified_only` · `route.middleware.budgeted` · `route.cache.vary_aware` · `route.error.http_redacted` · `route.body.status_canonical` · `route.ctx.extension_typed` · `route.nonce.redacted` · `route.path.syntax_closed` · `route.middleware.qualified` · `route.app.global_middleware` · `route.validation.before_effect` · `route.output.declared`

A lista completa, com teste nomeado e contraexemplo, está em [`MODULE.md`](MODULE.md).

## Não fazer

- Não usar `get_route!`, `route!`, `params!`, `mount` ou `mount_raw`: saíram da superfície em 0.2.0.
- Não passar parâmetro como destino, URL absoluta, `javascript:`, `data:` ou travessia para `link`/`Redirect`.
- Não confiar em `Authorization: Bearer` como evidência de autoridade; só o authorizer decide.
- Não esperar que `auth = public` desligue headers, CSRF ou orçamento.
- Não escrever `parts_mut` nem mapa mutável de extensões.
- Não editar `llms.txt`, `llms-full.txt` ou `index.json` à mão.
- Não escrever `?v=` à mão, não esperar fallback revalidável e não usar `CachePlan::public` para prazo longo.

## Verificação

```sh
./tools/verify.sh
./tools/verify.sh --json
cargo test --workspace --all-features --locked
cargo test --workspace --no-default-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
```

`--strict` encerra `false` enquanto houver `not_run`; não é selo de pronto. O que foi medido está em [`docs/evidence/README.md`](docs/evidence/README.md).

Leitura: [`README.md`](README.md) → [`MODULE.md`](MODULE.md) → [`llms.txt`](llms.txt) → [`llms-full.txt`](llms-full.txt) → [`SKILL.md`](SKILL.md). Decisões: [`docs/adr/`](docs/adr/).
