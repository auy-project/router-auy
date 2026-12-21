# O root: `auy` central

O plano do root vive fora deste workspace (`auy/docs/design/05-root-e-pontes.md`); o arquivo não
está disponível aqui e não é link verificado.

Fronteira registrada aqui:

- `router-auy` não depende de `html-auy`, `css-auy` nem `template-auy`; toda conversão é do root.
- O que este módulo já entrega ao root: `RouteSpec`/registry, `Csp` tipada, `CspNonce`,
  `CachePlan`/`ETag`, `CsrfConfig`, `Authorizer`, `RateLimiter`, `NonceSource`,
  `ConfirmationLedger`/`EffectRequest`/`EffectDecision`, `WebMcpForm`/`AgentEvent`, `link` e
  `AssetSource`/`Asset`/`AssetKey` com `Routes::assets`.
- Decisões aceitas: D1 router emite CSP; D2 vocabulário de protocolo no router; D3 `OperationId`
  no router; D4 contrato declarativo + lint de consumidor; D5 `_method` só troca o método em rota
  que declara `FormMethod`; sem declaração o POST permanece.

Gates de módulo/golden/CLI: `not_run` (dono `auy-router`); próximo comando `./tools/verify.sh --strict`.
