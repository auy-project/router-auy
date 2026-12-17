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
Plano de implementação (cadeia, DoD, validação, fire-test): [`docs/implementation/README.md`](docs/implementation/README.md).

Roteamento SSR seguro e tipado: o matcher é [`axum`/`matchit`](https://docs.rs/matchit/latest/matchit/), a tipagem de caminho é [`axum-extra::TypedPath`](https://docs.rs/axum-extra/latest/axum_extra/routing/trait.TypedPath.html). O projeto não cria DSL de rotas nem segundo roteador.

## Fronteira

- **Entra:** `RouteSpec` por operação, links tipados, registry fechado, política de headers/cookies, validação de input antes do caso de uso, derivação de `GET`/`POST` e `304`/`HEAD`.
- **Não entra:** manipulação de `String` de path no handler, autorização global por ordem de middleware, `Response` própria, `IntoResponse` próprio.
- **Sentido da dependência:** `router-auy` adaptaxum; não conhece regras de negócio, HTML, CSS ou banco.

## Contrato mínimo

```rust
pub trait RouteSpec: sealed::Sealed {
    const PATH: &'static str;
    const METHOD: Method;
    type Params: TypedPath + DeserializeOwned;  // newtypes, nunca String
    type Body: DeserializeOwned;
    type Output: IntoResponse;
    const AUTH: AuthRequirement;                // Public | Authenticated(Level); Level é enum local, mapeado para Assurance no root
}
pub fn mount<R: RouteSpec, H>(router: Router, handler: H) -> Router;
pub fn link<R: RouteSpec>(params: &R::Params) -> axum::http::Uri;
```

## Invariantes

`route.typed.params` · `route.registry.closed` · `route.link.typed` · `route.headers.canonical` (`Content-Security-Policy`, `Referrer-Policy`, `X-Content-Type-Options`, `frame-ancestors`) · `route.cookie.scoped` (`__Host-`, `HttpOnly`, `Secure`, `SameSite`, valor nunca escolhido pelo request) · `route.validation.before_effect` · `route.no_path_compiler` · `route.conditional.before_use_case` (`If-None-Match`/`HEAD` → `304` sem banco).

`trybuild` cobre captura órfã, verbo errado e troca de newtypes; conflito global de rotas é teste no manifesto, não macro própria.

Contrato completo e "Não fazer" em [`MODULE.md`](MODULE.md).
