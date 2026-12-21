# Arquivos especiais: namespace, registro e serving

> Estado: **registro, geração e serving implementados** em `src/special.rs` (`SpecialPath`,
> `SpecialFile`, `SpecialSource`, `compile`) e `Routes::special`. O conteúdo declarativo continua
> sendo gerado pelo root `auy gen` ou pelo app. O contrato normativo é
> [`../../MODULE.md`](../../MODULE.md).

## 1. Problema e dono

`robots.txt`, `sitemap.xml`, `/.well-known/security.txt`, `manifest.webmanifest`, `llms.txt`,
`agents.json`, `mcp.json` e companhia não são páginas nem arquivos de aplicação: são **recursos
HTTP em caminhos canônicos**, cada um com um path fixado por especificação ou convenção, um
`Content-Type` próprio, uma política de cache e uma possibilidade real de colisão.

Sem um dono único, cada aplicação reinventa o path, o header e a regra de precedência. O dono é o
`router-auy`, porque ele já é a autoridade sobre o espaço de URLs:

| Propriedade existente | Invariante em `MODULE.md` | Por que importa aqui |
|---|---|---|
| Registro fechado de operações | `route.registry.closed` | Caminho especial não é ação padrão; fora do registro é 404 com lista de opções |
| Asset por manifesto | `asset.manifest.exact` | `/.well-known/security.txt` é chave de manifesto, não leitura de disco |
| Identidade por conteúdo | `asset.cache.immutable` | O `ETag` vem do hash do conteúdo, não de `mtime` |
| Headers canônicos | `route.headers.canonical` | `Content-Type` e `X-Content-Type-Options` derivados, nunca escritos no handler |
| Origem declarada | `route.authority.before_effect` | `agents.json`/`mcp.json` descrevem o que a `OriginPolicy` já limita |
| `HEAD` equivalente | `route.head.equivalent` | Todo arquivo especial responde `HEAD` com o mesmo status e sem corpo |

O router é dono do **path, do registro e do serving**. Ele não é dono do **conteúdo**: quem tem o
dado gera os bytes.

## 2. Modelo proposto

Um único registro fechado, compilado no boot:

```text
SpecialFile {
    path: SpecialPath,        // newtype, nunca &str livre
    media: MediaType,         // fixado na tabela da seção 4
    source: SpecialSource,    // Static | Generated | Operations
    cache: CachePlan,         // revalidação, não immutable
}
```

- `SpecialPath` é um enum fechado ou um newtype validado contra a tabela. Um valor fora da
  tabela não compila; um path repetido falha no boot.
- O registro é a única fonte de verdade. `robots.txt` e `sitemap.xml` derivam do mesmo
  `RouteRegistry`, então não podem divergir.
- Os bytes moram no manifesto de integridade, como qualquer asset. O router nunca abre um
  arquivo do filesystem por requisição.
- Nenhum handler gera arquivo especial por request. Geração é de build.

## 3. `/.well-known/` é namespace compartilhado

`/.well-known/` é reservado pela RFC 8615 e será disputado por mais de um módulo:

| Módulo | Entradas previstas |
|---|---|
| `router-auy` | `security.txt`, `agents.json`, `mcp.json`, `tdmrep.json` |
| `auth-auy` | `openid-configuration`, `jwks.json`, `oauth-authorization-server`, WebAuthn |
| app/root | `carbon.txt`, `change-password`, `nodeinfo` e afins |

Regra: **um registro, no router**. `auth-auy` registra suas entradas tipadas nele; não cria um
segundo diretório well-known nem escreve `/.well-known/...` como string. Caminho duplicado,
shadowing de prefixo ou entrada sem dono falha no boot, não no primeiro request.

Crawler desconhecido em `/.well-known/` recebe 404: a RFC permite ignorar o que não se conhece, e
o registro fechado proíbe ação padrão.

## 4. Caminhos, meios e fontes

A tabela é a população inicial. `MediaType` é fixado por path; extensão do request nunca decide o
tipo.

| Caminho | `Content-Type` | Fonte dos bytes | Cache |
|---|---|---|---|
| `/robots.txt` | `text/plain; charset=utf-8` | Gerado: visibilidade das operações + linha `Sitemap:` | Revalidação curta |
| `/sitemap.xml` | `application/xml; charset=utf-8` | Gerado: projeção das operações indexáveis | Revalidação curta |
| `/.well-known/security.txt` | `text/plain; charset=utf-8` | Config do app (`Contact`, `Expires`, `Policy`) | Revalidação curta |
| `/.well-known/agents.json` | `application/json` | Gerado: registry de operações + origens | Revalidação curta |
| `/.well-known/mcp.json` | `application/json` | Gerado: registry de operações | Revalidação curta |
| `/.well-known/tdmrep.json` | `application/json` | Declarativo do app | Revalidação curta |
| `/.well-known/carbon.txt` | `text/plain; charset=utf-8` | Declarativo do app | Revalidação curta |
| `/llms.txt`, `/llms-full.txt` | `text/markdown; charset=utf-8` | Gerado a partir da documentação | Revalidação curta |
| `/ai.txt`, `/brand.txt` | `text/plain; charset=utf-8` | Declarativo do app | Revalidação curta |
| `/ads.txt`, `/app-ads.txt` | `text/plain; charset=utf-8` | Declarativo do app | Revalidação curta |
| `/humans.txt` | `text/plain; charset=utf-8` | Declarativo do app | Revalidação curta |
| `/manifest.webmanifest` | `application/manifest+json` | Gerado do `Pwa` do `html-auy` | Revalidação curta |
| `/opensearch.xml` | `application/opensearchdescription+xml` | Gerado do registro de busca | Revalidação curta |
| `/favicon.ico`, ícones | `image/x-icon`, `image/png` | Asset de build | `immutable` só com `?v=` canônico gerado por `Asset::versioned_url()` |

`favicon` em `image/svg+xml` não é servido pela origem sem CSP sandbox: um SVG aberto
diretamente como documento executa script no contexto da origem. Ícone SVG só como `<img>` em
documento confiável, ou com a mesma política de `serve_untrusted`.

Observações:

- **Nada em path fixo é `immutable`.** `asset.cache.immutable` vale para assets cuja URL traz o `?v=` canônico gerado pelo router; hash só no path não basta.
  `robots.txt` e `sitemap.xml` mudam entre deploys: `ETag` forte do conteúdo e revalidação.

- `sitemap.xml` exige metadado por operação: `indexable`, URL canônica e origem de `lastmod`. Sem
  isso, o sitemap seria uma segunda lista de rotas mantida à mão.
- `security.txt` tem `Expires`. O build recusa um arquivo vencido ou perto do vencimento; isso é
  um gate de geração, não um handler.
- `llms.txt` é intenção, não contrato: não há negociação por `User-Agent` nem bypass de
  `OriginPolicy` para "modo IA".

## 5. Fronteira com o root `auy`

O [root](../integration/01-root-auy.md) enxerga todos os contratos, então a geração mora no CLI dele:

```text
router_auy::RouteRegistry ─┐
router_auy::SpecialFile  ──┼──> auy gen ──> manifesto de integridade ──> router serve
docs/ + Pwa + config     ──┘
```

- `auy gen` lê o registro e os dados, produz bytes e os entrega ao manifesto.
- O router valida o manifesto no boot e serve com a política declarada.
- O app declara os arquivos estáticos; não escreve caminho em código.
- O `html-auy`/`template-auy` referenciam o path por tipo (ver
  `template-auy/docs/design/24-arquivos-especiais.md`), nunca por literal.

## 6. Invariantes candidatos

Só entram em `MODULE.md` com teste, população e erro acionável:

| Candidato | Regra | Teste |
|---|---|---|
| `special.registry.closed` | Só path registrado é servido; `/.well-known/` desconhecido é 404 | `unknown_well_known_is_404` |
| `special.registry.unique` | Path duplicado ou shadowing de prefixo falha no boot | `duplicate_special_path_fails_boot` |
| `special.media_type.fixed` | `Content-Type` vem da tabela, nunca da extensão do request | `special_media_type_is_fixed` |
| `special.cache.revalidated` | `ETag` do conteúdo e revalidação; sem `immutable` em path fixo | `special_is_not_immutable` |
| `special.generated.build_only` | Bytes vêm do manifesto; nenhum handler lê disco ou gera por request | `no_request_reads_filesystem` |
| `sitemap.derived` | Operação indexável aparece no sitemap; não indexável não aparece | `sitemap_matches_route_registry` |

## 7. Não fazer

- Não aceitar `"/robots.txt"` como string livre do app.
- Não criar segundo diretório `/.well-known/` em `auth-auy` ou no app.
- Não servir por `ServeDir` ou leitura de disco; asset é chave de manifesto.
- Não tratar arquivo de IA como modo alternativo que relaxa origem, CSRF ou orçamento.
- Não escolher conteúdo por `User-Agent` ou header do request.
- Não prometer que crawlers de IA respeitam `llms.txt`: o arquivo é declaração de intenção.

## 8. Critério de aceitação

Um único registro de arquivos especiais; boot que recusa path duplicado, fora da tabela ou fora de
`/.well-known/` quando a entrada for well-known; `Content-Type` derivado do path; `ETag` do
manifesto; sitemap projetado do `RouteRegistry`; `HEAD` equivalente; nenhum literal de path em
`html-auy`, `template-auy` ou no app.
