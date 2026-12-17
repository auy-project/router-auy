# Entrega de scripts, hints HTTP e workers

> Estado: asset por manifesto, CSP, `ETag` e `CachePlan` são contrato; `/sw.js`
> (`Routes::service_worker`), `Link` de preload (`RouteSpec::PRELOAD`) e `Speculation-Rules`
> (`RouteSpec::SPECULATION_RULES`) estão implementados. `103` não tem API no axum 0.8.9: o
> `hyper` 1.x expõe `on_informational`, mas o axum não a reexporta; volta quando o axum expuser.
> Caddy é o proxy oficial.

## 1. Fronteira

```text
html-auy:     Hint, FetchPriority, ServiceWorker::PATH, JsonLd
template-auy: quais assets/hints por view, prioridade resolvida no root
router-auy:   Link header, 103, Speculation-Rules, CSP, cache, content-type, serving
Caddy:        compressão, HTTP/3, 103 quando suportado
app:          conteúdo de /sw.js, workers, analytics
```

O router não decide o que pré-carregar; ele publica o que a composição declarou e serve o que o
manifesto contém.

## 2. O que o router entrega

| Superfície | Contrato | Regra |
|---|---|---|
| `/sw.js` | asset de path fixo (`html_auy::ServiceWorker::PATH`) | `text/javascript`; cache revalidável, **nunca** `immutable` |
| Web Worker | asset de manifesto | `text/javascript`; CSP precisa permitir (`worker-src` ou fallback) |
| Script de módulo | asset com hash | `text/javascript`, `ETag` do conteúdo, cache imutável |
| `Link: <...>; rel=preload` | política do adaptador | só recurso público e estático; nunca URL de sessão |
| `103 Early Hints` | política opcional | `hyper` expõe `on_informational`; `axum` ainda não tem suporte de primeira classe; medir antes |
| `Speculation-Rules` | política opcional | mesmo origin, regra explícita, nunca página autenticada |
| CSP | `Csp` derivada | `script-src` com nonce/`strict-dynamic`; sem `unsafe-inline`/`unsafe-eval` |
| Compressão | Caddy ou origem | uma camada; `Vary: Accept-Encoding` de um dono |
| `Vary` | `VaryKey` fechado | nunca `User-Agent` |

## 3. `103` é medição, não default

- Só faz sentido com TTFB alto e recursos críticos já conhecidos no início do stream.
- Só recursos públicos e estáticos; hint de URL de sessão vaza.
- Suporte varia por navegador e CDN; o Caddy sozinho não garante.
- Entra como política do adaptador com ADR e medição (LCP p50/p95), não como contrato.

## 4. Speculation Rules

- Preferir o header `Speculation-Rules` ao `<script type="speculationrules">` inline: o
  `html-auy` proíbe script inline.
- Somente mesmo origin, com regra explícita, nunca prerender de página autenticada.
- Prerender executa JS e requests: orçamento e `Sec-Purpose` precisam ser considerados.
- Sem medição, fica desligado.

## 5. Service worker

- `/sw.js` é path fixo; mudar o path quebra o registro.
- Cache curto/revalidação: o navegador só troca o worker se os bytes mudarem; `immutable` impede a
  atualização.
- Service worker não pode ser gate de HTML: crawler de IA não o executa.
- O router serve o asset; o app escreve o conteúdo e a estratégia.

## 6. Caddy

- `encode` do Caddy e variantes da origem não podem coexistir.
- `103` depende de CDN/plugin; não prometer no default.
- Não fazer pré-renderização por `User-Agent` no edge: é cloaking e segunda representação.
- Não usar ESI: o Caddy não implementa nativamente e fragmentar título/canonical é risco.
- `X-Forwarded-*` só é autoridade com `trusted_proxies`.

## 7. Invariantes candidatos

| Candidato | Regra | Teste |
|---|---|---|
| `sw.revalidated` | `/sw.js` nunca é `immutable` | `service_worker_is_revalidated` |
| `worker.media_type` | Worker e módulo servidos como `text/javascript` | `worker_content_type` |
| `hint.http_public_only` | `Link`/`103` só com recurso público e estático | `hint_has_no_session_url` |
| `speculation.same_origin` | Speculation Rules só mesmo origin e não autenticada | `speculation_rejects_authenticated` |
| `script.vary_closed` | `Vary` nunca inclui `User-Agent` | `vary_has_no_user_agent` |

## 8. Não fazer

- Não detectar crawler de IA para servir HTML diferente.
- Não injetar script inline em página de erro, redirect ou fallback.
- Não cachear `/sw.js` como imutável.
- Não criar `Vary: User-Agent`.
- Não prometer `103` ou Speculation sem medição.

## 9. Critério de aceitação

`/sw.js` revalidado; workers com media type e CSP permitidos; hints só públicos; uma camada de
compressão; nenhum UA na chave de cache; `103`/Speculation desligados até ADR com medição.
