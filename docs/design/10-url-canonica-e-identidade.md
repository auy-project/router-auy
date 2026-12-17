# URL canônica e identidade de página

> Estado: **canonical e normalização implementados** (`redirect::canonical`, `308` de barra final
> e de `Host` divergente via `with_canonical_redirects`); `hreflang` e JSON-LD seguem documentados. Metadados e JSON-LD ficam em `html-auy`
> (forma) e no root `auy` (grafo). Ver
> [`html-auy/docs/design/31-identidade-seo-e-jsonld.md`](https://github.com/st-all-one/html-auy/blob/main/docs/design/31-identidade-seo-e-jsonld.md).

## 1. O que o router possui

```text
OriginPolicy (manifesto) + RouteSpec (path) ──> Href canônico
                                                  │
              ┌───────────────────────────────────┼───────────────────────────────┐
              ▼                                   ▼                               ▼
   <link rel="canonical">              SeoData::canonical              JSON-LD "url"/"@id"
   (html-auy)                         (template-auy)                  (root auy)
```

Uma única derivação. O router não conhece `meta`, Schema.org ou Open Graph; ele garante que a URL
usada por todos eles é a mesma e é a declarada.

## 2. Regras de canonicalização

| Regra | Origem |
|---|---|
| Esquema e host vêm da `OriginPolicy` do manifesto | `route.authority.before_effect` |
| Path vem da `RouteSpec`; parâmetro só entra na URL canônica se a operação o declarar | `route.registry.closed` |
| Query string de rastreamento (`utm_*`, `fbclid`, …) nunca é canônica no `<link rel=canonical>` | política do adaptador |

A query de rastreamento é ignorada **só na URL canônica do documento**: redirecionar para fora
dela quebraria analytics e links de campanha de terceiros. O `308` normaliza path e origem, nunca
remove parâmetro.
| Barra final é a declarada na `RouteSpec`; a variante é redirecionada, não duplicada | `RouteSpec` |
| `Host` e `X-Forwarded-*` do request não escolhem a URL canônica | `route.authority.before_effect` |
| Requisição em origem não canônica recebe `308` para a canônica (mesmo path) | `OriginPolicy` |

`hreflang`: cada rota de locale tem seu próprio canonical; os alternates apontam para URLs
absolutas das outras rotas, nunca para o request atual.

## 3. Fronteira

| Decisão | Dono |
|---|---|
| Origem, path, redirect e `Href` | `router-auy` |
| `<link rel="canonical">`, `og:url`, hreflang no documento | `html-auy` |
| `SeoData::canonical` e ordem de alternates | `template-auy` |
| `@id`/`url` do JSON-LD e merge do grafo | root `auy` |
| `robots.txt`/`sitemap.xml` | `router-auy` ([`09-arquivos-especiais.md`](09-arquivos-especiais.md)) |

## 4. Invariantes candidatos

| Candidato | Regra | Teste |
|---|---|---|
| `canonical.from_route` | URL canônica é projeção de `OriginPolicy` + `RouteSpec`, nunca do request | `canonical_ignores_host_header` |
| `canonical.origin_declared` | Origem canônica está no manifesto; origem desconhecida não gera link | `canonical_origin_must_be_declared` |
| `canonical.single` | Uma operação tem exatamente uma URL canônica; variantes redirecionam | `trailing_slash_redirects_308` |
| `alternate.absolute` | Todo `hreflang` é absoluto e aponta para rota registrada | `hreflang_targets_registered_route` |

## 5. Não fazer

- Não criar `<meta>` de SEO no router; ele é HTTP, não documento.
- Não derivar canonical de `Host` ou de `X-Forwarded-Host` não validado.
- Não manter uma segunda lista de rotas para sitemap ou canonical: projete o `RouteRegistry`.
- Não prometer que redirect resolve conteúdo duplicado por si só: `noindex` e canonical são do
  documento.

## 6. Critério de aceitação

O mesmo `Href` alimenta canonical, `og:url` e `@id` de página; nenhuma variante de URL indexável
sem redirect; sitemap e canonical projetam o mesmo registry; `Host` do request não muda a saída.
