# router-auy

> **Estado:** implementação local em andamento. Existe o crate `router-auy` neste diretório, ainda sem publicação nem release.
Plano de adesão AIOA (rascunho): [`docs/design/00-plano-aioa.md`](docs/design/00-plano-aioa.md).
Defesa e desempenho (rascunho): [`docs/design/01-defesa-e-desempenho.md`](docs/design/01-defesa-e-desempenho.md).
Integração com IA (rascunho): [`docs/design/02-integracao-ia-profunda.md`](docs/design/02-integracao-ia-profunda.md).
Síntese das referências e rascunho inicial: [`docs/design/03-rascunho-inicial.md`](docs/design/03-rascunho-inicial.md).
Três frentes (ergonomia, HTTP/CDN, IA) e a prova do fire-test: [`docs/design/04-tres-frentes-e-fire-test.md`](docs/design/04-tres-frentes-e-fire-test.md).
Web Vitals e os dez pontos de entrega: [`docs/design/05-dez-pontos-e-web-vitals.md`](docs/design/05-dez-pontos-e-web-vitals.md).
Hardening em profundidade (CSRF, XSS, headers, IP, escopo): [`docs/design/07-hardening-em-profundidade.md`](docs/design/07-hardening-em-profundidade.md).
Adaptador, conformidade e revisão dos desenhos: [`docs/design/08-adaptador-e-conformidade.md`](docs/design/08-adaptador-e-conformidade.md).
Arquivos especiais (robots, sitemap, well-known, IA): [`docs/design/09-arquivos-especiais.md`](docs/design/09-arquivos-especiais.md).
URL canônica e identidade de página: [`docs/design/10-url-canonica-e-identidade.md`](docs/design/10-url-canonica-e-identidade.md).
Headers HTTP e entrega com Caddy: [`docs/design/11-headers-e-politica-de-resposta.md`](docs/design/11-headers-e-politica-de-resposta.md).
Entrega de scripts, hints HTTP e workers: [`docs/design/12-entrega-de-scripts-e-hints.md`](docs/design/12-entrega-de-scripts-e-hints.md).
Métodos HTTP, status e propriedades: [`docs/design/13-metodos-e-status-http.md`](docs/design/13-metodos-e-status-http.md).
418 I'm a teapot (piada opt-in endurecida): [`docs/design/14-teapot-418.md`](docs/design/14-teapot-418.md).
Plano de implementação (cadeia, DoD, validação, fire-test): [`docs/implementation/README.md`](docs/implementation/README.md).

Roteamento SSR seguro e tipado: o matcher é [`axum`/`matchit`](https://docs.rs/matchit/latest/matchit/), a tipagem de caminho é o contrato selado `PathParams` (o consumidor implementa com newtypes; `TypedPath` é uma implementação possível, não uma dependência). O projeto não cria DSL de rotas nem segundo roteador.

## Fronteira

- **Entra:** `RouteSpec` por operação, links tipados, registry fechado, política de headers/cookies, validação de input antes do caso de uso, derivação de `HEAD` a partir de `GET`, `OPTIONS` da rota e `304` condicional.
- **Não entra:** manipulação de `String` de path no handler, autorização global por ordem de middleware, `Response` própria, `IntoResponse` próprio.
- **Sentido da dependência:** `router-auy` adapta o `axum`; não conhece regras de negócio, HTML, CSS ou banco.

## Contrato mínimo

```rust
pub trait RouteSpec: sealed::Sealed {
    const OP: OperationId;
    const METHOD: Method;
    const AUTH: AuthRequirement;               // Public | Authenticated
    const EFFECT: EffectClass;                 // ReadOnly | Mutating | Consequential
    type Params: PathParams;                   // newtypes; PATH mora aqui
    type Body: DeserializeOwned;
    type Output: Project;
}
pub fn mount<R: RouteSpec, H, T>(routes: Routes<S>, handler: H) -> Routes<S>;
pub fn link<R: RouteSpec>(params: &R::Params) -> Result<axum::http::Uri, RouteError>;
```

## Ergonomia

`Routes::new(state)` guarda o estado do composition root; `finish()` devolve
`App<()>`, que serve por `App::serve(listener)` ou `Service`. `assets("/", ...)`
monta na raiz.

```rust
use router_auy::adapter::{Ctx, RouteResult};

async fn search(ctx: Ctx<SearchParams>) -> RouteResult {
    let query = ctx.query::<Query>().await?;
    // ...
}

let app = Routes::new(state)
    .mount::<SearchParams, _, _>(search)
    .finish();
```

`get_route!` cobre `GET` estático; `route!` completa um tipo de parâmetros
existente e aceita método, auth, efeito, corpo, saída, content type e constantes
extras. `RouteResult<T>` é `Result<T, RouteError>`.

`Ctx<R>` é o extractor tipado, sempre o último argumento: params, headers,
método, URI e cookie. `query`, `json`, `form`, `bytes`, `nonce` e `client_ip`
consomem o restante da requisição.

## Invariantes

`route.typed.params` · `route.registry.closed` · `route.link.typed` · `route.headers.canonical` (`Content-Security-Policy`, `Referrer-Policy`, `X-Content-Type-Options`, `frame-ancestors`) · `route.cookie.scoped` (`__Host-`, `HttpOnly`, `Secure`, `SameSite`, valor nunca escolhido pelo request) · `route.validation.before_effect` · `route.no_path_compiler` · `route.conditional.before_use_case` (`If-None-Match`/`HEAD` → `304` sem banco).

Conflito global de rotas é teste no manifesto, não macro própria. Limite conhecido: o primeiro
extractor do handler ser `R::Params` não é imposto pelo tipo (o `Handler` do `axum` fixa a aridade
antes da checagem); capturas órfãs e `Path<String>` ainda compilam.

Contrato completo e "Não fazer" em [`MODULE.md`](MODULE.md).
