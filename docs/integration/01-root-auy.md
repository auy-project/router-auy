# O root: `auy` central

O plano do root vive no repositório `auy`, em
[`docs/design/05-root-e-pontes.md`](../../../auy/docs/design/05-root-e-pontes.md), porque o root
é feito por fora deste módulo.

Fronteira registrada aqui:

- `router-auy` não depende de `html-auy`, `css-auy` nem `template-auy`; toda conversão é do root.
- O que este módulo já entrega ao root: `RouteSpec`/registry, `Csp` tipada, `CspNonce`,
  `CachePlan`/`ETag`, `CsrfConfig`, `Authorizer`, `RateLimiter`, `NonceSource`,
  `ConfirmationLedger`/`EffectRequest`/`EffectDecision`, `WebMcpForm`/`AgentEvent`, `link` e
  `AssetSource`/`Asset`/`AssetKey` com `Routes::assets`.
- Decisões aceitas: D1 router emite CSP; D2 vocabulário de protocolo no router; D3 `OperationId`
  no router; D4 contrato declarativo + lint de consumidor; D5 sem override de método.
