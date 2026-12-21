# 0009 — Cabeçalhos de proxy, CORS, digest e consumidor

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

O adaptador já derivava `X-Forwarded-For`, `Vary: Origin`, `ETag` e o baseline de segurança, mas
quatro lacunas apareceram no uso real: `Forwarded` (RFC 7239) não era lido; CORS não emitia
credenciais nem headers legíveis e respondia preflight com `Access-Control-Allow-Origin` para
método não registrado; assets e conteúdo não confiável não tinham digest da representação; e não
existia caminho sancionado para headers de responsabilidade do consumidor (`Accept-CH`, `COEP`,
`Reporting-Endpoints`, `Server-Timing`, `X-Robots-Tag`). Sem isso, cada consumidor era levado a
middleware próprio fora do contrato.

## Pedido

Manter a origem canônica como configuração, nunca como header de request; derivar CORS da política
declarada; publicar digest verificável sem comprimir no router; e oferecer um único caminho,
validado no boot, para headers extras do consumidor — sem permitir que ele altere o baseline.

## População afetada

Integrador atrás de proxy reverso, cliente browser com CORS, consumidor que verifica integridade de
representação e equipe que precisa de headers operacionais. Nenhuma pessoa usuária muda de
comportamento de autorização, CSRF ou cache.

## Oráculo

**Derivado** da RFC 7239 para `Forwarded`, do contrato CORS para preflight, da RFC 9530 para
`Repr-Digest` e da invariante de baseline de segurança do módulo. O oráculo não prova interoperabilidade
com proxies específicos nem com navegadores reais.

## Contraexemplo

`Forwarded: for=203.0.113.9` com peer não confiável troca o IP do cliente; `Vary: Origin` aparece em
rota same-origin; preflight com `Access-Control-Request-Method: DELETE` recebe
`Access-Control-Allow-Origin`; `206` carrega digest do range em vez da representação completa;
`with_response_headers([("x-content-type-options", "nosniff")])` sobrescreve o baseline.

## Alternativa real

Deixar cada consumidor registrar middleware `axum` próprio para esses cabeçalhos e aceitar
`X-Forwarded-*` de qualquer peer. Rejeitada: dois caminhos para a mesma resposta, nenhuma validação
no boot e risco de confundir identidade de cliente e origem canônica com texto de request.

## Escolha

- `authority::client_ip` lê `Forwarded` da direita para a esquerda antes do legado
  `X-Forwarded-For`; `for=` aceito simples, entre aspas e IPv6 entre colchetes. `by`, `proto`,
  `host`, `secret`, `unknown` e obfuscados são ignorados. `X-Forwarded-Host`/`Proto` continuam
  fora: origem é `with_canonical_origin`.
- `OriginPolicy::with_credentials()` e `OriginPolicy::with_readable_headers(&[...])` declaram CORS;
  `#[route(..., cors_credentials = bool, cors_expose = ["header", ...])]` emite as constantes.
  `exposed` permanece `frame-ancestors`. Preflight só dá grant ao método registrado, mantendo
  `204` com `Allow` completo.
- `Asset` calcula `sha-256=:<base64>:` no boot e expõe `repr_digest()`. `serve_asset` e
  `serve_revalidated` emitem `Repr-Digest` em `200`, `206` e `304`; `serve_untrusted` calcula no
  retorno. `Content-Digest` não entra porque o router não comprime.
- `Routes::with_response_headers([...])` aceita pares `(&'static str, &'static str)`, valida no
  `finish()` e aplica a todas as respostas com `entry().or_insert()`. Nomes inválidos, valores
  inválidos e baseline protegido viram `UnsafeManifest`. Handler e política continuam com
  precedência; com `HANDLER_CACHE`, `Cache-Control`/`ETag`/`Content-Type`/`Content-Length`/`CSP`
  são do handler.
- Codificador base64 interno em `asset.rs`, sem dependência nova; o digest é calculado uma vez por asset.

## Consequência

- Nomes públicos novos: `OriginPolicy::credentials`, `OriginPolicy::readable`, `with_credentials`,
  `with_readable_headers`, `Asset::repr_digest`, `Routes::with_response_headers`.
- Opções novas de `#[route]`: `cors_credentials` e `cors_expose`, listadas em `ROUTE_OPTIONS`.
- Codificador base64 interno em `asset.rs`, sem dependência nova; o digest é calculado uma vez por asset.
- Testes: `forwarded_chain_respects_trusted_proxies`, `forwarded_quoted_and_bracketed_nodes_are_parsed`,
  `forwarded_untrusted_peer_and_obfuscated_nodes_are_ignored`, `forwarded_takes_precedence_over_legacy_xff`,
  `cors_credentials_and_readable_headers_follow_the_declaration`,
  `preflight_with_unregistered_method_omits_cors_grant`, `etag_is_content_identity`,
  `asset_conditional_range_and_head`, `global_response_headers_cover_success_error_options_asset_and_304`,
  `handler_header_wins_over_global_default` e `global_response_headers_reject_unsafe_pairs_at_boot`.

## Não provado

Que proxies reais emitam `Forwarded` exatamente no subconjunto aceito; que clientes usem
`Repr-Digest` sem suporte de `Content-Digest`; ou que a allowlist de nomes de header cubra toda
política operacional. Nenhum teste de navegador ou interoperação foi executado.

## Gatilho de reavaliação

Novo proxy que exija `by=` para decidir confiança; cliente que comprima no router; necessidade de
header operacional que hoje é protegido por baseline; ou divergência entre preflight e registry
após mudança de método.
