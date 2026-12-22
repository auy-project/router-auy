# ADR 0017 — Superfície para storage, capabilities e conteúdo em stream

**Status:** aceita para `router-auy` `0.3.0`.

## Contexto

O módulo `storage` precisa servir arquivos locais/S3-like por URL assinada, aceitar upload por
PUT de capability, entregar bytes ao antivírus sem bufferizar e responder `200`/`206`/`304`/`416`
a partir de metadados já calculados. O router não pode conhecer disco, S3, antivírus nem
assinatura: essas decisões continuam no storage.

O router já tinha a maior parte da política, mas faltavam peças declarativas:
política de `Referrer-Policy` e `CORP` por rota, allowlist de headers no preflight CORS,
rota de capability sem CSRF, stream de resposta não confiável, orçamento de bytes no
`BodyStream` e helpers públicos de condicional/range para reutilizar a mesma regra HTTP.

## Decisão

1. **Política de segurança por rota.** `RouteSpec` ganha `REFERRER_POLICY` (default
   `StrictOriginWhenCrossOrigin`) e `CROSS_ORIGIN_RESOURCE_POLICY` (`Option`, default `None`),
   emitidos por `#[route]` como `referrer_policy = ...` e `corp = ...`. O adaptador aplica o
   override da rota depois do baseline global e também em respostas de erro daquela rota;
   handlers não podem enfraquecer o valor declarado. `SecurityHeaders` ganha
   `cross_origin_resource_policy(CrossOriginResourcePolicy)` e
   `cross_origin_opener_policy(bool)`.
2. **CORS declarativo.** `OriginPolicy::with_allowed_headers(...)` e
   `#[route(..., cors_allow_headers = [...])]` substituem o reflexo de
   `Access-Control-Request-Headers`. O preflight só concede origem/método/headers quando a origem
   é declarada, o método é registrado e cada header pedido está na allowlist; o middleware CORS
   não duplica headers em respostas `OPTIONS` de preflight.
3. **Capability de upload.** `CsrfRoute::Capability("motivo")` (macro
   `csrf = capability("motivo")`) dispensa CSRF em rota pública com bearer de capability no
   path/sem cookie de sessão. Exige motivo, `auth = public` e nunca cookie de sessão; não exige
   allowlist de origem (um cliente sem `Origin` pode fazer PUT), mas se `Origin` vier, a
   allowlist da rota continua valendo. `CsrfRoute` passa a ser `#[non_exhaustive]`.
4. **Resposta não confiável em stream.** `untrusted::Untrusted` constrói os headers a partir de
   tipo detectado, nome sanitizado, `length` e `repr_digest` opcionais;
   `serve_untrusted_stream(body, ...)` devolve `200` para `Body`/stream sem recomputar o digest.
   Para `206`/`304`/`416`, o consumidor monta a resposta e aplica `Untrusted::apply_headers` ou
   `Untrusted::headers`.
5. **Orçamento de bytes no stream de request.** `Ctx::body_stream()` conta cada frame contra
   `BUDGET.body_bytes`; ultrapassar o limite devolve `RouteError::BodyTooLarge` e encerra o
   stream. `DefaultBodyLimit::max(BUDGET.body_bytes)` continua impedindo extração acima do
   limite antes do handler.
6. **Helpers HTTP públicos de storage.** `policy` exporta `evaluate_conditional_representation`
   (pré-condições para existência conhecida), `ByteRange`, `RangeDecision`, `evaluate_range`
   (`Range`/`If-Range`/multi-faixa) e `unsatisfiable_content_range`. `AssetVersion::from_digest`
   aceita SHA-256 já observado no upload/storage; `asset::versioned_cache` e `ASSET_CACHE`
   concentram a regra de `?v=` imutável.
7. **Resposta de erro com `HANDLER_CACHE`.** Em resposta de erro ou redirect, o adaptador força
   `Cache-Control: no-store`; não presume que o handler cuidou de cache em falha.

## Consequências

- **Mudança observável (0.3.0):** rotas CORS que usavam headers não simples precisam declarar
  `cors_allow_headers`; o preflight não reflete mais headers arbitrários. `CsrfRoute` deixa de
  ser enum exhaustive e ganha `Capability`.
- O storage usa os helpers sem reimplementar semântica HTTP; `ETag`/`Repr-Digest` são calculados
  uma vez no upload e reutilizados em `206` e em stream.
- `Referrer-Policy: no-referrer` e `CORP` por rota deixam URLs assinadas e conteúdo de usuário
  declararem a política sem depender de middleware global.
- `BodyStream` agora cobra o orçamento durante a leitura; stream infinito não pode consumir
  memória nem banda sem limite.
- O router continua sem porta de storage, banco ou antivírus; a fronteira de confiança permanece
  no composition root que monta rota + storage + política.

## Evidência

- `adapter::tests::security_extensions::{capability_route_skips_csrf_and_applies_route_policies,
  preflight_grants_only_declared_request_headers}`
- `adapter::tests::body_extensions::body_stream_enforces_route_budget`
- `untrusted::tests::stream_response_keeps_metadata_without_recomputing`
- `registry::entry::tests::csrf_capability_requires_public_auth_without_origin_allowlist`
- `adapter::tests::group_04::{asset_conditional_range_and_head, asset_is_served_with_content_identity}`
- `asset::tests::etag_is_content_identity`

## População afetada

Consumidores do router que declaram rotas CORS, rotas de capability, `BodyStream` ou servem
conteúdo de usuário; o módulo `storage` é o primeiro consumidor dessa superfície. Nenhum
endpoint é escondido ou dispensado de autoridade pela nova API.
