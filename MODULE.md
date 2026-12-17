---
id: route
token: route-spec
name: Roteamento seguro e tipado
owner: auy-router
summary: Projeta operações em rotas tipadas, links e headers/cookies canônicos sobre axum.
public:
  contracts: [RouteSpec, RouteRegistry, LinkBuilder, ResponsePolicy]
  events: []
data:
  tables: []
  migrations: migrations/
commands:
  test: cargo nextest run -E 'package(router-auy)'
  verify: cargo run -p auy -- verify module=route --strict
  context: cargo run -p auy -- ctx module=route --brief
read_first: [MODULE.md, route.contract, mount.rs, mount.test, headers.rs]
invariants:
  - id: route.typed.params
    rule: "Nenhum handler público recebe Path<String> ou HashMap; capturas são newtypes validados."
    test: ui.path_string_rejected
  - id: route.registry.closed
    rule: "Operação fora do registro falha com unmatched.operation e lista de opções, nunca ação padrão."
    test: dispatch.unknown_operation_fails_loud
  - id: route.link.typed
    rule: "Todo link interno nasce de RouteSpec; nenhuma string de URL no código de UI."
    test: link.renamed_route_breaks_compile
  - id: route.headers.canonical
    rule: "CSP, Referrer-Policy, X-Content-Type-Options e frame-ancestors são derivados no adaptador, não escolhidos no handler."
    test: headers.canonical_order
  - id: route.cookie.scoped
    rule: "Cookies usam __Host-, HttpOnly, Secure e SameSite; valor e destino nunca são escolhidos pelo chamador."
    test: cookie.scoped_by_root
  - id: route.validation.before_effect
    rule: "Input é validado no adaptador antes do caso de uso; campos não declarados são descartados."
    test: boundary.input_before_use_case
  - id: route.no_path_compiler
    rule: "Não existe roteador, parser de path ou DSL próprios: axum, matchit e TypedPath são a única verdade."
    test: boundary.imports
  - id: route.conditional.before_use_case
    rule: "If-None-Match e HEAD são resolvidos antes do caso de uso; 304 não toca banco nem renderiza."
    test: cache.conditional_skips_use_case
---

# Roteamento seguro e tipado

## Como mudar
- Nova operação: `RouteSpec` com newtypes e política declarada; link gerado pelo tipo; teste `trybuild` se a captura mudar.
- Novo header: política canônica no adaptador, ADR com população afetada e teste de ordem/golden.
- Nova regra de cache: `public.cache` no manifesto do módulo consumidor; router apenas deriva `CacheKey`/`Vary`.

## Não fazer
- Não criar DSL de path, roteador próprio, `Response` própria ou `IntoResponse` paralelo.
- Não usar autorização global por ordem de registro; autoridade é por requisição.
- Não aceitar parâmetro como destino, URL livre, `javascript:`/`data:` ou cookie escolhido pelo request.
- Não esconder endpoint: toda operação registrada é chamável e passa por política declarada.
