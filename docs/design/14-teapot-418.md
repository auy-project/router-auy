# 418 I'm a teapot: especificação de rota de piada endurecida

> Estado: **implementado** como operação opt-in (`teapot::Teapot`, `Project`), com teste de
> ponta a ponta. `OPTIONS` automático já existe, então `Allow` inclui `OPTIONS`. `418` é código reservado/não padronizado para uso
> geral (nasceu de uma RFC de brincadeira). A piada só é aceitável se for uma operação normal,
> opt-in e invisível para o modelo de segurança.
>
> Regra central: `418` **não** é `RouteError`, não é fallback, não é default e não é variante de
> `404`/`405`. É uma rota como qualquer outra, com corpo estático.

## 1. Decisão

| Decisão | Valor |
|---|---|
| Quem habilita | o consumidor, registrando a operação; nunca o crate por default |
| Caminho | escolhido pelo consumidor, interno e explícito (exemplo: `/teapot`); nunca reservado, nunca well-known |
| Métodos | `GET`; `HEAD` derivado |
| Corpo | constante `text/plain`, sem dado da requisição |
| Identidade | nenhuma: sem auth, cookie, sessão ou efeito |
| Cache | `no-store` |
| Redirecionamento | nenhum |
| Log e limites | os mesmos de qualquer rota; nenhuma isenção |

## 2. Modelo de ameaça

| Ameaça | Como a especificação elimina |
|---|---|
| Shadowing de rota | path explícito no registro fechado; conflito com rota existente falha no boot |
| Oráculo de autenticação | rota pública, fora de prefixos protegidos; mesma resposta com ou sem credencial |
| XSS/reflexão | corpo constante `text/plain; charset=utf-8`; nenhum path, query, header ou UA é ecoado |
| Cache poisoning | `no-store`; sem negociação e sem `Vary` |
| CSRF | só `GET`/`HEAD`, sem cookie e sem efeito; métodos inseguros recebem `405` |
| Confusão de método | `_method` não se aplica; `Allow` derivado do registro |
| Evasão de log | o `418` aparece no access log como qualquer status; nada é filtrado por ser piada |
| Esgotamento de recurso | corpo estático, sem parsing de corpo, sob o mesmo semáforo de concorrência |
| Squatting de well-known | path fora de `/.well-known/`, `robots.txt`, `sitemap.xml`, `llms.txt`, `mcp.json`, `agents.json` |
| Abuso de redirect | nenhum `Location` |
| Vazamento de header | sem `Set-Cookie`, `Server` ou `X-Powered-By`; headers de segurança da política continuam aplicados |

## 3. Contrato da operação

| `RouteSpec` | Valor | Razão |
|---|---|---|
| `OP` | id único, ex.: `teapot` | registro fechado |
| `METHOD` | `GET` | `HEAD` vem da derivação; `OPTIONS` do default |
| `AUTH` | `Public` | não há identidade a proteger nem a revelar |
| `EFFECT` | `ReadOnly` | nenhum efeito, nenhum ledger |
| `CACHE` | `CachePlan::NO_STORE` | `4xx` não é cacheável por default |
| `ORIGINS` | `SAME_ORIGIN` | sem CORS |
| `BUDGET` | default | corpo pequeno e fixo |
| `TIMEOUT` | `None` | sem trabalho assíncrono |
| `HEAD_STATIC` | `false` | não há validador; o default executa e descarta um corpo constante |
| `CSP` | `STRICT` | headers normais; a resposta é texto, não HTML |
| `VARY` | vazio | sem negociação |
| `COOKIE` | `NONE` | sem sessão |
| `CONTENT_TYPE` | `text/plain; charset=utf-8` | sem superfície de HTML |
| `CONTENT_LENGTH` | `BODY.len()` | constante |
| `CSRF` | `Inherit` | `GET` seguro não pede token |
| `Params` | newtype sem segmentos | path declarado pelo consumidor |
| `Body` | `()` | nenhum corpo aceito |
| `Output` | `Teapot` | tipo dedicado que projeta a resposta fixa |

## 4. Resposta

```text
HTTP/1.1 418 I'm a teapot
Content-Type: text/plain; charset=utf-8
Content-Length: 13
Cache-Control: no-store
```

Corpo, byte a byte:

```text
I'm a teapot.
```

Regras:

- `StatusCode::IM_A_TEAPOT` do crate `http`, nunca um `418` numérico solto.
- `Output` é um tipo dedicado (`Teapot`) que implementa `Project`; não é `RouteError`, não é
  `IntoResponse` paralelo e não aceita parâmetro.
- Nenhum `format!`, `write!` ou interpolação no corpo.
- Headers de segurança da política continuam sendo aplicados; suprimi-los seria um caso especial
  no caminho de headers.
- `HEAD` tem o mesmo status, `Content-Type` e `Content-Length`, sem corpo.
- `OPTIONS` automático responde `204` com `Allow: GET, HEAD, OPTIONS`.
- `POST`, `PUT`, `PATCH`, `DELETE`, `TRACE` e `CONNECT` nunca alcançam o handler: `405` + `Allow`
  (ou recusa de boot para `TRACE`/`CONNECT` registrados).

## 5. Invariantes

| Id | Regra | Teste |
|---|---|---|
| `teapot.opt_in` | só existe quando registrado; path desconhecido continua `404` | `teapot_is_never_a_fallback` |
| `teapot.static_body` | corpo constante; nenhum dado da requisição é refletido | `teapot_ignores_request_data` |
| `teapot.safe` | só `GET`/`HEAD`; `Allow` correto nos demais | `teapot_allows_only_safe_methods` |
| `teapot.head_equivalent` | `HEAD` repete status e headers, sem corpo | `teapot_head_matches_get` |
| `teapot.no_identity` | sem cookie, auth, efeito ou redirect | `teapot_has_no_side_effects` |
| `teapot.observed` | não é isento de log nem de limite de concorrência | `teapot_is_logged_like_any_route` |

## 6. Testes obrigatórios

1. `GET /teapot` → `418`, corpo exato, `Content-Type`, `Content-Length`, `Cache-Control: no-store`.
2. `HEAD /teapot` → mesmo status e headers, corpo vazio.
3. `POST /teapot` → `405`, `Allow: GET, HEAD, OPTIONS`, handler não executa.
4. `GET /teapot?x=<script>` e headers hostis → corpo inalterado e sem eco.
5. Rota não registrada → `404`, nunca `418`.
6. Registro duplicado ou path conflitante → erro de boot, não shadowing.
7. Com e sem credencial → resposta idêntica.
8. `Location` e `Set-Cookie` ausentes.
9. O status aparece no access log da integração.
10. O effect ledger não é consultado.

## 7. Critério de aceitação

A piada é aceita se, e só se: for opt-in; não criar variante de erro; não alterar `404`/`405`;
não refletir entrada; não criar identidade, cookie ou redirect; não fugir de log ou limite; e tiver
os testes acima verdes. Qualquer desvio deixa de ser piada e vira superfície.

## 8. Não fazer

- Não adicionar `418` ao fallback, ao `ErrorEnvelope` ou ao mapeamento de `RouteError`.
- Não criar `RouteError::Teapot`.
- Não usar `/.well-known/teapot` nem ocupar path de arquivo especial.
- Não definir cookie, `Location` ou `Vary`.
- Não isentar a rota de rate limit, log ou orçamento de concorrência.
- Não usar HTML com script ou estilo inline na piada.
