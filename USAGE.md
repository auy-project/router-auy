# router-auy — guia de uso

`router-auy` é uma superfície tipada sobre `axum`: a macro declara a operação, `Ctx<R>` atende a requisição e o registry é fechado antes do efeito.
`0.2.0`, `0.2.1`, `0.3.0` e `0.4.0` estão publicadas; `0.5.0` é esta árvore (tag `v0.5.0`, upload pelo job de tag do CI) e adiciona origem canônica com dono, erros de domínio e CSRF stateless.

## Instalar

```toml
[dependencies]
router-auy = "0.5.0"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

| Feature | Default | O que liga |
|---|---|---|
| `axum-adapter` | sim | macros, `Ctx`, `Routes`/`App` e o adaptador `axum` |
| `serve` | sim | `App::serve` (`axum/tokio`, `tokio/net`) |
| `multipart` | não | decodificador `multipart/form-data` |

`--no-default-features` mantém só o contrato puro, sem adaptador, macros, `Ctx` ou `serve`. O consumidor declara apenas `router-auy`; `router-auy-macros` é o companion interno com parser e codegen, reexportado pela superfície.

## Primeira operação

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

`#[app]` acrescenta `.finish()` ao corpo: o registry sobe fechado e validado. `scope!` devolve `Routes<S>` e prova em compile time que não há método+path nem operação duplicados.

## Declarar a rota

```rust
#[route(GET, "/entry/:id/comment/:commentId", "comment.show", auth = public)]
#[derive(Deserialize)]
struct Comment { id: u64, comment_id: u64 }
```

- `METHOD` é obrigatório; `OP` é `module.operation`; o handler é inferido do último segmento de
  `OP` ou declarado com `handler = path`.
- O path aceita literais e capturas `:name` ou `{name}`. `:commentId` vira `comment_id` no campo.
- A struct de parâmetros implementa `Deserialize` e declara um campo por captura; struct unitária
  só vale sem captura. `Path<String>` ainda compila por limite do adaptador, mas não é o contrato.
- Sintaxe fechada: `?`, `#`, regex, catch-all `*`, captura duplicada e mais de 26 capturas não
  compilam.
- Toda operação registrada é chamável; operação desconhecida responde `unmatched.operation` com as
  opções válidas, nunca uma ação padrão.

## Opções de `#[route]`

| Opção | Default | Uso |
|---|---|---|
| `handler = path` | último segmento de `OP` | handler explícito |
| `middleware = [path, ...]` | vazio | middleware só desta rota |
| `auth = public\|authenticated` | `authenticated` | requisito de sessão |
| `effect = read_only\|mutating\|consequential` | pelo método | `GET`/`HEAD`/`OPTIONS` são leitura |
| `body = T` | nenhum | corpo tipado, decodificado antes do handler |
| `query = Q` | nenhum | query tipada, decodificada antes do handler |
| `output = T` | `Response` | saída projetada por `Project` |
| `body_decoder = path` | JSON/urlencoded | decodificador próprio (ex.: `multipart::decode::<T>`) |
| `budget = (bytes, events, concurrent)` | `(1 MiB, 1024, 64)` | orçamento do corpo e do stream |
| `timeout = seconds` | sem timeout | prazo do middleware, decodificação e handler |
| `cache = private\|no_store\|public(seconds, "version")` | ver abaixo | plano de cache |
| `last_modified = seconds` | nenhum | `Last-Modified` do plano |
| `handler_cache = bool` | `false` | handler dono de `ETag`/`Cache-Control`/`Content-Type`/`Content-Length` |
| `head_static = bool` | `false` | `HEAD` sem executar o handler (só assets) |
| `content_type = "type"` | `application/json` | tipo da representação usado pela política |
| `vary = ["header", ...]` | vazio | headers que variam a resposta |
| `cookie = session("name")` / `cookies = [session("name"), transient("name", seconds)]` | nenhum | cookie de sessão principal e cookies adicionais; nomes não podem duplicar |
| `form_method = ignore\|put\|put_patch\|put_patch_delete` | `ignore` | aceita `_method` de formulário |
| `csp = strict\|same_origin\|inline\|CAMINHO` | `strict` | política de CSP; `CAMINHO` é uma constante `Csp` |
| `preload = ["path", ...]` | vazio | `Link: rel=preload` de asset servido pelo app |
| `indexable = bool` | `false` | entra no `sitemap.xml` (só `GET`, sem captura) |
| `origins = ["https://...", ...]` | same-origin | allowlist de origem/CORS |
| `cors_credentials = bool` | `false` | `Access-Control-Allow-Credentials` |
| `cors_expose = ["header", ...]` | vazio | `Access-Control-Expose-Headers` |
| `cors_allow_headers = ["header", ...]` | vazio | allowlist de `Access-Control-Request-Headers` no preflight |
| `csrf = exempt("motivo")\|capability("motivo")\|stateless("motivo")` | herda | isenção nomeada, rota de capability pública ou rota pública sem cookie sem CSRF/Origin ausente |
| `referrer_policy = strict_origin_when_cross_origin\|no_referrer\|same_origin` | `strict_origin_when_cross_origin` | `Referrer-Policy` da rota |
| `corp = same_origin\|same_site\|cross_origin` | default do app | override de `Cross-Origin-Resource-Policy` da rota |

Cache default: `GET`/`HEAD` público e de leitura recebe `public(60, "v1")`; as demais rotas, `CachePlan::PRIVATE`. A macro só emite prazo até 86400 s.

`csp = same_origin` emite `Csp::STATIC` (`script-src 'self' 'nonce-...'`, sem `strict-dynamic`, `style-src 'self' 'unsafe-inline'`). `csp = inline` emite `Csp::INLINE` (`'unsafe-inline'` sem nonce/hash de script) e é sempre declaração explícita. `frame-ancestors` vem de `OriginPolicy`.

## O que `finish()` recusa

| Regra | Motivo |
|---|---|
| registry vazio | nenhuma operação para servir |
| operação ou método+path duplicado | conflito no registry |
| rota autenticada sem `Authorizer` | ninguém decide |
| rota autenticada sem `WWW-Authenticate` | RFC 9110 exige o desafio |
| efeito consequente sem `ConfirmationLedger` | efeito sem confirmação |
| origem canônica ausente para rota same-origin fora de `GET`/`HEAD` | origem não verificável |
| rota com sessão/mutação autenticada sem CSRF (salvo isenção declarada) | requisição cruzada |
| `TRACE`/`CONNECT` | métodos proibidos |
| cache público sem prazo nem `Last-Modified`, imutável sem `max-age` | resposta sem validade |
| cache imutável ou acima de 1 dia sem `AssetVersion` | invalidação impossível |
| `head_static` sem `handler_cache` nem validador | `HEAD` sem identidade |
| `indexable` em método que não é `GET` | sitemap não enumera |
| `preload` de path que não é asset público | link para recurso não servido |
| origem canônica ausente para rota same-origin não segura | origem não verificável |
| origem canônica, desafio ou configuração de CSRF inválidos | manifesto inseguro |
| arquivo especial duplicado ou colidindo com rota | path ambíguo |

## Ler a requisição com `Ctx<R>`

`Ctx<R>` é o único argumento do handler.

| Chamada | Devolve | Observação |
|---|---|---|
| `ctx.params()` | `&R::Params` | path já extraído |
| `ctx.headers()` | `&HeaderMap` | headers do request |
| `ctx.method()` / `ctx.uri()` | `&Method` / `&Uri` | método e URI |
| `ctx.cookie("name")` | `Option<&str>` | valor cru |
| `ctx.state::<S>()` | `Option<&S>` | estado do app quando o tipo confere; divergente é `None` |
| `ctx.header("name")` | `Option<&str>` | valor textual de um header |
| `ctx.extension::<T>()` | `Option<&T>` | extensões da requisição |
| `ctx.authorization()` / `ctx.authorization_context::<T>()` | `Option<&Grant>` / `Option<&T>` | grant selado e contexto opaco do `Authorizer` |
| `ctx.decoded_query()` | `Option<&R::Query>` | só com `query = Q` declarado |
| `ctx.decoded_body()` | `Option<&R::Body>` | só com `body = T` declarado |
| `ctx.query::<T>().await` | `Result<T, RouteError>` | quando não há query declarada |
| `ctx.queries::<T>("tag")` | `Result<Vec<T>, RouteError>` | valores repetidos; ausência é vetor vazio |
| `ctx.json::<T>().await` / `ctx.form::<T>().await` | `Result<T, RouteError>` | consome o `Ctx` |
| `ctx.bytes().await` | `Result<Bytes, RouteError>` | consome o `Ctx`, sob o orçamento |
| `ctx.body_stream()` | `BodyStream` | consome o `Ctx`; frames sem bufferizar via `.next().await` |
| `ctx.nonce().await` | `Result<Arc<str>, RouteError>` | mesmo nonce do header CSP |
| `ctx.client_ip().await` | `Result<Option<IpAddr>, RouteError>` | cadeia confiável |

Com `body`/`query` declarados, use `decoded_body`/`decoded_query`: o adaptador já leu e validou uma vez.

## Respostas

`response::{empty, text, html}` constroem uma resposta `200 OK` sobre `Response<Body>`, os tipos
canônicos do adaptador — não há resposta própria nem `IntoResponse` paralelo:

```rust
#[route(GET, "/ok", "site.ok", auth = public, content_type = "text/plain; charset=utf-8")]
#[derive(Deserialize)]
struct OkRoute;

async fn ok(_: Ctx<OkRoute>) -> RouteResult {
    Ok(response::text("ok"))
}
```

Sem `handler_cache`, a política da rota continua dona do `Content-Type`: declare `content_type`
compatível (ou `handler_cache = true`) para a representação do handler prevalecer.

Saída tipada continua via `output = T` e `Project` (devolva `T`, não `Response`):

```rust
use router_auy::redirect::Redirect;
use router_auy::teapot::Teapot;

#[route(GET, "/old", "site.old", auth = public, output = Redirect)]
#[derive(Deserialize)]
struct Old;

async fn old(_: Ctx<Old>) -> RouteResult<Redirect> {
    Redirect::see_other::<OkRoute>(&OkRoute)
}

#[route(GET, "/teapot", "site.teapot", auth = public, output = Teapot,
        content_type = "text/plain; charset=utf-8")]
#[derive(Deserialize)]
struct TeapotRoute;

async fn teapot(_: Ctx<TeapotRoute>) -> RouteResult<Teapot> {
    Ok(Teapot)
}
```

## Estado do app

O estado vem de `scope! { state: S, ... }` ou `Routes::new(state)` e entra nas extensões:

```rust
async fn home(ctx: Ctx<Home>) -> RouteResult {
    let site = ctx.state::<Site>().expect("estado montado");
    // ...
}
```

Não existe extractor paralelo nem singleton global.

## Configurar antes do mount

`with:` é uma lista de chamadas do builder, aplicadas na ordem antes de qualquer rota:

```rust
scope! {
    state: Site,
    with: [
        with_canonical_origin("https://example.com"),
        with_authorizer(Arc::new(Auth)),
        with_auth_challenge("Bearer realm=\"api\""),
        with_csrf(CsrfConfig::new(secret, "__Host-session")),
        with_nonce_source(Arc::new(Nonce)),
    ],
    routes: [Search, Create],
}
```

| Chamada | Declara |
|---|---|
| `Routes::new(state)` | estado do app |
| `with_authorizer(Arc<dyn Authorizer>)` | porta de autorização |
| `with_auth_challenge(&'static str)` | `WWW-Authenticate` das respostas `401` |
| `with_csrf(CsrfConfig)` | política de CSRF |
| `with_canonical_origin(impl Into<Arc<str>>)` | origem pública do app; normalizada no `finish()` |
| `with_canonical_redirects()` | `308` quando `Host` diverge da origem |
| `with_nonce_source(Arc<dyn NonceSource>)` | nonce de CSP por resposta |
| `with_confirmation(Arc<dyn ConfirmationLedger>)` | ledger de efeitos consequentes |
| `with_confirmation_header(&'static str)` | header do id (default `x-confirmation-id`) |
| `with_trusted_proxies(TrustedProxies)` | proxies da cadeia de IP |
| `with_ip_policy(IpPolicySet)` | allow/deny de IP |
| `with_rate_limit(RateLimitPolicy, Arc<dyn RateLimiter>)` | limite e porta |
| `with_security_headers(SecurityHeaders)` | baseline (`MODERN` por default) |
| `with_response_headers([("nome", "valor")])` | defaults validados no boot |
| `assets(prefix, source)` | manifesto de assets |
| `special(SpecialFile)` | arquivo especial |
| `service_worker(Asset)` | `/sw.js` |
| `finish()` | fecha o registry em `Result<App, RouteError>` |

Configuração depois de qualquer mount (inclusive `assets`, `special` ou `service_worker`) é `UnsafeManifest` no `finish()`. `with_middleware`, `with_route_middleware`, `mount` e `mount_raw` são costuras `doc(hidden)` da macro e de testes, não superfície de uso.

## Autoridade, origem e limites

- `Authorizer::authorize(&AuthContext)` continua válido para decisões síncronas e produz uma
  autorização de sessão (`Authorization::session()`), que mantém a exigência de CSRF. Para
  sessão/risco/MFA assíncronos sobrescreva `Authorizer::decide`, que devolve `AuthorizerFuture`
  (`Pin<Box<dyn Future<Output = Result<Authorization, RouteError>> + Send>>`):
  `Authorization::bearer()`/`capability()` dispensam CSRF, `with_context(valor)` anexa um tipo
  opaco de identidade/sessão e `AuthContext` traz operação, método, path, headers, IP e
  `EffectClass`. `Grant` é a prova selada emitida pelo adaptador; o handler lê
  `Ctx::authorization()` e `Ctx::authorization_context::<T>()`.
- Decisões `StepUp`/`Enrollment`/`Review` viram `403` com códigos estáveis
  `auth.step_up_required`, `auth.enrollment_required` e `auth.review_required`; nunca executam
  o handler.
- `Authorization: Bearer` é sintaxe, não autoridade: só o `Grant` com `AuthMechanism::Bearer`
  devolvido pelo authorizer dispensa CSRF. `CsrfConfig::new(segredo, "__Host-session")` usa
  cookie `__Host-csrf` e header `x-csrf-token`; `with_names(cookie, header)` e `with_field(campo)`
  alinham com o formulário SSR. O token pode vir do header ou do campo `_csrf` (ou nome
  configurado) em `urlencoded`/`multipart`, com o corpo devolvido intacto ao handler.
  `csrf = exempt("motivo")` é exceção nomeada, com allowlist de origem e nunca com cookie de
  sessão; `csrf = capability("motivo")` é rota pública sem sessão (bearer no path), sem exigir
  allowlist quando não há `Origin`.
- Cookies: `RouteSpec::COOKIE` declara o cookie principal e `RouteSpec::COOKIES` (ou
  `cookies = [session("__Host-..."), transient("__Host-...", segundos)]` no `#[route]`) declara
  cookies adicionais como CSRF e estado OAuth/PKCE. Nomes duplicados falham no boot.
  `CookiePolicy::transient` limita `Max-Age` ao prazo declarado; `Max-Age=0` (com ou sem
  `Expires`) é aceito para deleção, e `Set-Cookie` fora da união declarada é recusado.
- Origem: `Origin` presente e não UTF-8 é negado; header ausente mantém o default. `OriginPolicy`
  é a allowlist; `with_exposed` controla `frame-ancestors`; `cors_allow_headers` é a allowlist do
  preflight (header pedido fora dela não recebe grant). A allowlist de `Origin` é checada antes
  da autenticação; `Sec-Fetch-Site` e CSRF são decididos depois do mecanismo verificado.
- IP: `TrustedProxies::parse(&["10.0.0.0/8"])` e `IpPolicySet::parse(IpPolicy::allow(...))`.
  `client_ip` lê `Forwarded` da direita para a esquerda antes de `X-Forwarded-For`, só atrás de hop
  confiável; `X-Forwarded-Host`/`Proto` nunca são usados.
- Rate limit: `RateLimitPolicy::new(burst, per_second).with_retry_after(Duration)`; `429` só traz
  `Retry-After` quando a política o declara.
- Confirmação: `ConfirmationLedger::decide_async(&EffectRequest)` (default adapta `decide`) recebe
  `effect`, `grant`, `headers` e `confirmation`; `Confirmed` libera, `Pending { id, diff }` responde
  `409` com id e diff, `Denied` responde `403`. O ledger deve amarrar a confirmação ao sujeito do
  `grant` e ao efeito.
- Requisição `0-RTT` não segura, ou com política de IP, responde `425 Too Early`.

## Middleware

```rust
use router_auy::prelude::*;

#[middleware]
async fn check(request: &mut Request) -> Result<(), RouteError> {
    // ...
    Ok(())
}

#[app(middleware = [check])]
fn app() -> Result<App, RouteError> {
    scope! { state: (), routes: [Search] }
}
```

`#[middleware]` gera o wrapper `__router_auy_middleware_<nome>`. Em `middleware = [auth::check]`, o path qualificado resolve para `auth::__router_auy_middleware_check`. `#[app(middleware = [...])]` é global; `#[route(..., middleware = [...])]` é da rota. A ordem é: `early-data` (425) → IP → allowlist de `Origin` → rate limit → `_method` → autoridade → `Sec-Fetch-Site`/CSRF → confirmação → `304`/`412` (fora de `handler_cache`) → concorrência → middleware → decodificação → nonce → handler; `timeout` envolve do middleware ao handler.

## Assets, arquivos especiais e service worker

```rust
use std::collections::BTreeMap;
use router_auy::asset::Asset;

#[app]
fn app() -> Result<App, RouteError> {
    let mut files = BTreeMap::new();
    files.insert("site.css", Asset::new(&include_bytes!("site.css")[..], "text/css", None)?);
    let _href = files["site.css"].versioned_url("/assets/site.css"); // ?v=<12 hex>
    scope! { state: (), routes: [Index] }.assets("/assets", files)
}
```

`Asset::new` calcula o SHA-256 uma vez e deriva `ETag`, `Repr-Digest`, `AssetVersion` e
`Content-Length`. `AssetSource` é implementado por `BTreeMap<&'static str, Asset>`; a chave é o path
decodificado sob o prefixo. `Routes::assets` serve `GET`/`HEAD`, `Range` de uma faixa e cache
imutável **só** quando `?v=` é exatamente `Asset::version()`; URL ausente ou divergente é `404`, sem
fallback revalidável.

| Plano | Uso |
|---|---|
| `CachePlan::PRIVATE` | resposta privada sem prazo |
| `CachePlan::NO_STORE` | não armazenar |
| `CachePlan::public(60s, "v1")` | público até 86400 s |
| `CachePlan::versioned(1 ano, version)` | longo com revalidação |
| `CachePlan::asset(version)` | `public, max-age=31536000, immutable` |
| `plan.with_last_modified(secs)` | acrescenta `Last-Modified` |

`AssetVersion::from_bytes(&bytes)` deriva a versão dos bytes; `AssetVersion::from_digest(&hash)`
reutiliza o SHA-256 já observado no upload/storage. O consumidor nunca escreve o hash; para cache
imutável, `asset::versioned_cache(version, uri)` só libera quando `?v=` casa.

```rust
scope! { state: (), routes: [Index, Manifest] }
    .special(SpecialFile::robots())
    .special(SpecialFile::sitemap())               // exige origem canônica
    .special(SpecialFile::declared(SpecialPath::SecurityTxt, &include_bytes!("security.txt")[..]))
    .service_worker(Asset::new(&include_bytes!("sw.js")[..], "text/javascript", None)?)
```

`SpecialPath` é allowlist fechada (`robots.txt`, `sitemap.xml`, `/.well-known/*`, `llms.txt`,
`manifest.webmanifest`, …) com `Content-Type` fixado pelo path. `/sw.js` é path fixo, revalidado,
nunca imutável. `SpecialFile::{robots, sitemap, agents_json, mcp_json}` projetam o registry.

Documentos selados em operação com `handler_cache`:

```rust
async fn home(ctx: Ctx<HomeParams>) -> RouteResult {
    let site = ctx.state::<Site>().expect("estado");
    Ok(site.index.document_response(ctx.method(), ctx.headers()))
}
```

`Asset::document_response` deriva `200`/`304`/`412` de `If-Match`, `If-None-Match`,
`If-Modified-Since` e `If-Unmodified-Since`, devolve corpo vazio em `HEAD` e emite `ETag`,
`Repr-Digest`, `Content-Type`, `Content-Length` e `Cache-Control: public, no-cache`.

## Links e redirects tipados

```rust
use router_auy::link::link;
use router_auy::redirect::{Redirect, canonical};

let uri = link::<Search>(&params)?;                       // caminho interno
let redirect = Redirect::see_other::<Create>(&params)?;   // 303, 307 ou 308
let absolute = canonical::<Search>("https://example.com", &params)?;
```

O destino nasce do `RouteSpec` e do `PathParams`. URL absoluta, `javascript:`, `data:` e travessia
são recusadas; não existe construtor de URL livre.

## Conteúdo de usuário

```rust
use router_auy::untrusted::{DetectedType, untrusted_file};

let detected = DetectedType::from_bytes(&bytes)
    .ok_or(RouteError::UnsupportedMediaType)?;
Ok(untrusted_file(bytes, detected, client_name))
```

O tipo é detectado nos bytes, não no nome nem no `Content-Type` do cliente. A allowlist cobre
imagem, áudio, vídeo, PDF e zip; HTML, SVG e JavaScript não têm variante. A resposta sempre traz
`nosniff`, CSP `default-src 'none'; sandbox`, `Content-Disposition` explícita e `private, no-store`;
só mídia renderizável sem script é `inline`. O nome do cliente é sanitizado. Para stream do
storage, `untrusted::Untrusted` + `serve_untrusted_stream(body, detected, name, length, digest)`
respondem `200` sem bufferizar nem recalcular `Repr-Digest`; em `206`/`304`/`416` aplique
`Untrusted::headers`/`apply_headers`. Detalhes em [`docs/usage/storage.md`](docs/usage/storage.md).

## Corpo em stream e multipart

`Ctx::body_stream()` entrega os frames do corpo sem carregar a representação inteira. Para
`multipart/form-data`, habilite a feature, implemente `FromMultipart` e declare
`body_decoder = router_auy::multipart::decode::<T>`:

```rust
use router_auy::multipart::{decode, field_error, FromMultipart, MultipartStream};
use router_auy::prelude::*;

#[derive(serde::Deserialize)]
struct FileSize { bytes: usize }

impl FromMultipart for FileSize {
    fn from_multipart(mut stream: MultipartStream) -> router_auy::contract::BodyFuture<Self> {
        Box::pin(async move {
            let mut bytes = 0usize;
            while let Some(mut field) = stream.next_field().await.map_err(field_error)? {
                while let Some(chunk) = field.chunk().await.map_err(field_error)? {
                    bytes += chunk.len(); // grave no storage em vez de bufferizar
                }
            }
            Ok(Self { bytes })
        })
    }
}

#[route(POST, "/file", "cms.media.file", body = FileSize,
        body_decoder = decode::<FileSize>,
        budget = (1_073_741_824 + 65_536, 1_024, 4), effect = mutating)]
#[derive(Deserialize)]
struct FileParams;
```

O adaptador aplica `DefaultBodyLimit::max(BUDGET.body_bytes)` antes da extração: o teto é o da
rota, não o limite padrão do adaptador. Acima dele a resposta é `413`; `field_error` reconhece
`LengthLimitError` mesmo após camadas de `Limited`. `TextFields` serve formulários só de texto.
`Ctx::body_stream()` desconta os bytes de cada frame do total `BUDGET.body_bytes` e devolve
`BodyTooLarge` ao ultrapassar o limite, encerrando o stream.

## Storage, capabilities e stream

Guia completo (upload em stream, antivírus, condicional/range, trust boundary e checklist) em
[`docs/usage/storage.md`](docs/usage/storage.md). Em resumo: rotas de upload assinado usam
`auth = public` e `csrf = capability("motivo")`; o bearer fica no
path e cookie de sessão é proibido. `origins` é opcional sem `Origin`; se `Origin` vier, a
allowlist precisa contê-lo. Declare `referrer_policy = no_referrer` e `corp = cross_origin` em
rotas de conteúdo/URL assinada; `cors_allow_headers` limita o preflight.
```rust
#[route(PUT, "/files/:token", "storage.upload", auth = public, effect = mutating,
        csrf = capability("URL assinada"), origins = ["https://app.example"],
        cors_allow_headers = ["content-type"], referrer_policy = no_referrer,
        corp = cross_origin)]
#[derive(Deserialize)]
struct UploadParams { token: String }
```
`serve_untrusted_stream(body, detected, name, length, digest)` responde `200` sem bufferizar nem
recalcular digest; para `206`/`304`/`416` use `Untrusted::headers`/`apply_headers`.
`policy::{evaluate_conditional_representation, evaluate_range, ByteRange, RangeDecision,
unsatisfiable_content_range}` centralizam `304`/`412`/`206`/`416`; `AssetVersion::from_digest`
e `asset::versioned_cache` reutilizam o SHA-256 calculado no upload.

## Projeção para agentes

O mesmo registry projeta `Surface::{tools, webmcp_forms, agent_events}`; ordem canônica, política
de origem e limites continuam os do dispatch HTTP. Guia em
[`docs/usage/agents.md`](docs/usage/agents.md).

## Erros

Envelope HTTP `{code, message, retryable?}` sem `reproduce`/dica/path cru; diagnóstico por
`RouteError::envelope()`. Erros de domínio usam `RouteError::domain(status, ErrorEnvelope)`; status e
regras em [`docs/usage/errors.md`](docs/usage/errors.md).

## Não fazer

- Não usar `get_route!`, `route!` ou `params!`: não existem em 0.5.0. `mount`/`mount_raw` existem só
  como costuras internas.
- Não passar parâmetro como destino, URL absoluta, `javascript:`, `data:` ou travessia para
  `link`/`Redirect`.
- Não confiar em `Authorization: Bearer` como autoridade.
- Não esperar que `auth = public` desligue headers, CSRF ou orçamento.
- Não escrever `parts_mut` nem mapa mutável de extensões.
- Não configurar origem/CSRF/limites depois do mount.
- Não escrever `?v=` à mão nem esperar fallback revalidável.
- Não editar `llms.txt`, `llms-full.txt`, `index.json`, golden ou sidecar à mão.

## Verificar

```sh
./tools/verify.sh
./tools/verify.sh --json
cargo test --workspace --all-features --locked
cargo test --workspace --no-default-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
```

`--strict` encerra `false` enquanto houver `not_run`; não é selo de pronto. O que foi medido está
em [`docs/evidence/README.md`](docs/evidence/README.md).

Leitura: [`README.md`](README.md) → [`MODULE.md`](MODULE.md) → [`llms.txt`](llms.txt) →
[`llms-full.txt`](llms-full.txt) → [`SKILL.md`](SKILL.md). Decisões: [`docs/adr/`](docs/adr/).
