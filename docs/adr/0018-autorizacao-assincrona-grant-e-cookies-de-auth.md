# ADR 0018 — Autorização assíncrona, grant contextual e cookies de autenticação

**Status:** aceita para `router-auy` `0.4.0`.
**Data:** 2026-12-22. **Dono:** `auy-router`. **Escadas afetadas:** C3 (crítico), L3, E2.

## Gatilho

A integração com `auth-auy` exige decisão por requisição com sessão, assurance, step-up e risco,
além de confirmar efeitos consequentes contra o ator autorizado. A porta anterior
`Authorizer::authorize` era síncrona, devolvia só `Ok/Err`, e o gate checava CSRF antes de produzir
qualquer evidência verificada; o ramo `verified` era inalcançável e uma mutação bearer autenticada
não conseguia atravessar a política. `EffectRequest` não carregava a autorização nem a classe de
efeito, o ledger era síncrono, `CsrfConfig` só lia header e `CookiePolicy` representava um único
cookie de sessão sem prazo transitório.

## Pedido

“O usuário do router autenticado precisa chegar ao handler com a decisão de autoridade e o
contexto opaco, sem que o handler monte token, cookie ou confirme efeito consequente.” A mudança
pertence à superfície do router; o `auth-auy` continua responsável por login, sessão e assurance.

## População afetada

Consumidores do router que implementam `Authorizer`, `ConfirmationLedger`, declaram CSRF de
formulário SSR ou emitem cookies de sessão/CSRF/estado OAuth. O `auth-auy` e seus adaptadores são
beneficiados pela porta assíncrona e pelo contexto opaco; clientes sem autenticação continuam com o
mesmo caminho normal de rotas públicas.

## Oráculo

`derived`. Os testes de `adapter::tests::auth_gate` e `auth_integration` e o validador de
manifesto de `registry` julgam o comportamento observável de status, código de erro, execução do
handler e entrega do `Grant`. A decisão não prova a qualidade da política de autenticação do
consumidor nem substitui a revisão de segurança do `auth-auy`.

## Contraexemplo

- Header `Authorization: Bearer` forjado no request não pode dispensar CSRF nem criar `Grant`.
- `POST` público sem `Origin` e sem token CSRF não pode chegar ao handler.
- Sessão cross-site com cookie e CSRF válido, sob `OriginPolicy::SAME_ORIGIN` e
  `Sec-Fetch-Site: cross-site`, não pode atravessar o gate; `Bearer`/`Capability` verificados e a
  rota `csrf = capability` podem dispensar CSRF, mas `Origin` fora da allowlist continua `403`.
- Rota com cookie sem `CsrfConfig` ou efeito consequente sem `ConfirmationLedger` falha no boot.
- `decide_async` precisa ver `effect`, `grant` e `headers`; handler não pode executar antes da
  confirmação.

## Alternativa real

Manter `Authorizer::authorize` síncrono e deixar o handler consultar o `auth-auy` diretamente.
Custo: o adaptador não pode usar assurance/risco/MFA antes do efeito, a ordem CSRF/autoridade
continua insegura e cada handler reimplementa confirmação de efeito e vazamento de contexto. A
opção de middleware global de autorização foi rejeitada porque autoridade deve ser por requisição,
não por ordem de registro.

## Escolha

1. **Porta assíncrona retrocompatível.** `Authorizer` ganha `decide -> AuthorizerFuture`, com default
   que adapta `authorize` síncrono e classifica o sucesso como `Authorization::session()`. Novas
   implementações sobrescrevem `decide` e devolvem `Authorization` com
   `AuthMechanism::{Session,Bearer,Capability}` e contexto opaco `with_context`. `AuthContext`
   passa a incluir `effect: EffectClass`. O default de `authorize` nega (`Forbidden`).
2. **Grant selado com contexto.** O adaptador converte `Authorization` em `Grant` (não mais `Copy`;
   `Clone`), expondo `mechanism()`/`context::<T>()`. O handler lê `Ctx::authorization()` e
   `Ctx::authorization_context::<T>()`; nenhum texto do request fabrica o grant.
3. **Ordem do gate.** Antes da autoridade: IP, `early-data`, allowlist de `Origin` e rate limit.
   `_method` continua antes da autoridade para manter o método semântico. Depois de `decide` e do
   `Grant`: `Sec-Fetch-Site` e CSRF usam o mecanismo verificado. `Bearer`/`Capability` verificados
   e `csrf = capability` dispensam CSRF; `Session` e rotas públicas com cookie continuam exigindo.
   `Sec-Fetch-Site: cross-site` só é dispensado nesses mesmos casos não-ambientes; com origem
   declarada, `Origin` fora da allowlist continua negado antes do handler. A ausência de `Origin`
   em POST público sem CSRF ainda exige o header explícito, como antes.
4. **Decisões de assurance estáveis.** `RouteError` ganha `StepUpRequired`, `EnrollmentRequired` e
   `ReviewRequired` (`403`; códigos `auth.step_up_required`, `auth.enrollment_required`,
   `auth.review_required`), sem executar o handler. `Unauthenticated`/`Forbidden` permanecem para
   ausência de identidade e negação genérica.
5. **Efeito com autorização.** `EffectRequest` ganha `effect: EffectClass`, `grant: Option<&Grant>` e
   `headers: &HeaderMap`. `ConfirmationLedger` ganha `decide_async -> ConfirmationFuture` (default
   adapta `decide` síncrono; default de `decide` nega) e o adaptador aguarda a decisão antes do
   handler. O ledger deve amarrar a confirmação ao sujeito do `grant` e redigir o diff.
6. **CSRF de formulário.** `CsrfConfig` ganha `field_name()`/`with_field(...)` (`_csrf` default). Se o
   header configurado não existir, o adaptador lê o campo em
   `application/x-www-form-urlencoded`/`multipart/form-data` dentro de `BUDGET.body_bytes` e restaura
   o corpo. A comparação continua em tempo constante, casando cookie, sessão e token.
7. **Cookies múltiplos e transitórios.** `RouteSpec::COOKIES` adiciona cookies permitidos além de
   `COOKIE`; a macro aceita `cookies = [session("__Host-..."), transient("__Host-...", segundos)]`.
   `CookiePolicy` ganha `max_age: Option<Duration>` e `CookiePolicy::transient(...)`. O boot recusa
   nomes duplicados; a resposta valida `Set-Cookie` contra a união declarada, com `Max-Age` até o
   prazo e `Max-Age=0`/`Expires` aceitos para deleção. `ResponsePolicy` expõe
   `has_cookies()`/`allowed_cookies()`.

## Consequência

- **Mudança observável (0.4.0):** `Grant` não é mais `Copy`; `AuthContext` ganha `effect`;
  `CookiePolicy` ganha `max_age`; `EffectRequest` ganha campos; `Authorizer` e `ConfirmationLedger`
  ganham métodos com default compatível. Consumidores que constroem literais desses structs
  precisam incluir os campos; quem implementa `Authorizer::authorize`/`ConfirmationLedger::decide`
  continua compilando.
- Rotas bearer/API atravessam o gate sem cookie/CSRF quando o authorizer devolve
  `Authorization::bearer()`; um header `Authorization: Bearer` forjado continua sem efeito.
- O handler recebe identidade/sessão opaca uma única vez pelo `Grant`, e o ledger recebe a mesma
  prova para vincular confirmação e recibo ao ator; nenhum tipo de `auth-auy` entra no router.
- O router continua sem dependência de `auth-auy`, banco, KMS, OAuth ou criptografia de sessão.
  O composition root traduz `auth_auy::Decision` para `Authorization`/`RouteError` e implementa as
  portas assíncronas quando precisar de I/O.

## Evidência

- `adapter::tests::auth_integration::async_bearer_grant_skips_csrf_and_reaches_handler_with_context`
- `adapter::tests::auth_integration::step_up_decision_has_stable_error_code_and_never_reaches_handler`
- `adapter::tests::auth_integration::async_effect_ledger_receives_effect_and_verified_grant`
- `adapter::tests::auth_integration::csrf_accepts_urlencoded_and_multipart_form_token`
- `adapter::tests::auth_integration::multiple_and_transient_cookies_are_validated_and_deletion_is_allowed`
- `adapter::tests::auth_integration::transient_cookie_beyond_declared_prazo_is_rejected`
- `adapter::tests::auth_integration::duplicate_cookie_declarations_are_rejected_at_boot`
- `adapter::tests::auth_gate::{cross_site_session_is_denied_after_authorization,
  cross_site_bearer_grant_skips_fetch_site_and_csrf,
  cross_site_capability_route_skips_fetch_site_and_csrf}`
- `adapter::tests::group_05::bearer_header_is_not_authority_evidence`
- `error::tests::every_code_follows_commons_grammar`

## Não provado

A segurança da política de assurance, o conteúdo do contexto opaco e a correção do ledger de
confirmação fora dos testes de contrato; também não prova que o consumidor usa o `Grant` em todas
as ações sensíveis. A revisão de threat model do `auth-auy` permanece necessária.

## Gatilho de reavaliação

Mudança no conjunto de mecanismos de autorização, adoção de outro protocolo de sessão/cookie,
mudança da semântica de `Sec-Fetch-Site`/CSRF exigida por auditoria, ou evidência de que o custo
de contexto opaco/`Grant` não é aceitável em produção.
