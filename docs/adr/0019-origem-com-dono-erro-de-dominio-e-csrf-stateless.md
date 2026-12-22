# ADR 0019 — Origem canônica com dono, erro de domínio e `CsrfRoute::Stateless`

**Status:** aceita para a próxima minor de `router-auy`.
**Data:** 2026-12-22. **Dono:** `auy-router`. **Escadas afetadas:** C3 (crítico), L2, E1.

## Gatilho

A integração de demonstração com `storage-auy` expôs três atritos localizados no contrato do
router, sem pedir novo modelo de segurança:

1. `with_canonical_origin(&'static str)` obrigava origem vinda de configuração a `String` + vazamento
   estático ou recompilação; a normalização ainda era repetida entre o adaptador e `special`.
2. Handlers precisavam montar JSON próprio para erros de domínio (`storage.state_conflict`, por
   exemplo), perdendo `code`/`reproduce`/`hint`/`retryable` e a redação única do envelope HTTP.
3. Emitir um ticket de upload em `POST` público sem sessão obrigava a declarar
   `csrf = capability("...")`, semanticamente falso: a rota emite a capability, não é autenticada
   por ela.

## Pedido

Permitir origem canônica com dono sem `Box::leak`, drenar erros de domínio pelo mesmo envelope
do router sem expor diagnóstico no HTTP e declarar explicitamente uma rota pública sem sessão que
dispensa CSRF, mantendo `Sec-Fetch-Site: cross-site` e allowlist de `Origin` fechados.

## População afetada

Consumidores que configuram `Routes::with_canonical_origin`, handlers que retornam erro de caso de
uso no `RouteError` e rotas públicas sem cookie que emitem ticket/capability. O `storage-auy` e o
composition root deixam de duplicar serialização de erro; clientes novos com origem literal
continuam compilando.

## Oráculo

`derived`: testes do adaptador e do registry:

- `adapter::tests::group_02::canonical_origin_owned_normalizes_scheme_host_and_default_port_at_finish`
- `adapter::tests::auth_gate::stateless_route_skips_csrf_without_session_and_still_checks_origin`
- `registry::tests::csrf_stateless_requires_public_auth_without_session_cookie`
- `error::tests::domain_error_uses_declared_status_and_redacts_http_diagnostics`
- `router-auy-macros` parser `parses_stateless_csrf_option`.

## Contraexemplo

- Origem `String::from("HTTPS://Example.COM:443")` sem normalização no `finish()` enseja redirect
  errado, ausência de HSTS ou allowlist divergente; origem com path deve falhar `UnsafeManifest`.
- `RouteError::domain` com `hint`/`reproduce` jamais pode vazá-los no corpo HTTP, mas deve
  preservar `code`, `message`, status declarado e `retryable`.
- `csrf = stateless` com `auth = authenticated`, cookie de sessão, motivo vazio, origem hostil ou
  `Sec-Fetch-Site: cross-site` deve falhar; ausência de `Origin` em cliente não-browser deve passar.

## Alternativa real

Manter `&'static str` e `csrf = capability`, serializando erros no handler. Custo: configuração de
runtime exige vazamento estático, cada handler replica o envelope e a rota que emite ticket mente
sobre quem a autoriza. Um middleware global de erro foi rejeitado pela regra de autoridade por
requisição e por não conhecer o status declarado do caso de uso.

## Escolha

1. **Origem com dono.** `Routes::with_canonical_origin` aceita `impl Into<Arc<str>>`; o `finish()`
   normaliza (esquema/host/padrão de porta) e valida uma vez. Literais `&'static str` continuam.
2. **Erro de domínio.** `RouteError::domain(status, ErrorEnvelope)` usa o status declarado e o
   envelope como código/mensagem/retryable; `envelope()` mantém diagnóstico e `http_envelope()`
   omite `reproduce`/`hint`. `ErrorEnvelope` passa ao prelude.
3. **CSRF stateless.** `CsrfRoute::Stateless("motivo")` é exposto por `csrf = stateless("motivo")`.
   `finish()` exige motivo não vazio, `auth = public` e cookie ausente. Em runtime dispensa CSRF e
   a exigência de `Origin` ausente, mas `Sec-Fetch-Site: cross-site` e `Origin` fora da allowlist
   continuam negados; `Capability` mantém o comportamento anterior.

## Consequência

Mudança aditiva de superfície (`0.x` sobe minor): `CsrfRoute` ganha variante, `RouteError` ganha
variante e construtor, `with_canonical_origin` aceita tipos com dono. Nenhum caminho de autorização
é relaxado: stateless é público, sem cookie, e não substitui capability em upload autenticado por
token no path. Documentação de uso, invariantes e CHANGELOG acompanham o diff.

## Evidência

Testes nomeados no Oráculo, mais `cargo test --all-features --locked -p router-auy` e
`./tools/verify.sh`; ADR sem prova de segurança de política do consumidor.

## Não provado

Adequação da política de origem/CSRF de um consumidor concreto, uso correto de `RouteError::domain`
em todos os handlers e normalização de hosts internacionais/IDN (a gramática continua ASCII e
fechada).

## Gatilho de reavaliação

Surgimento de rota pública sem sessão que precise de `Sec-Fetch-Site: cross-site`, mudança de
regras de origem canônica ou um erro de domínio que exija status dinâmico fora do conjunto HTTP
declarado.
