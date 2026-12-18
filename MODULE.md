---
id: route
token: route-spec
name: Roteamento seguro e tipado
owner: auy-router
summary: Projeta operações em rotas tipadas, links internos validados e headers/cookies canônicos sobre axum.
public:
  contracts:
    - RouteSpec
    - RouteRegistry
    - RouteEntry
    - ResponsePolicy
    - RouteError
    - ErrorEnvelope
    - OperationId
    - CsrfRoute
    - SecurityHeaders
    - PathParams
    - ETag
    - Asset
    - DetectedType
    - untrusted_file
    - AssetKey
    - AssetSource
    - Csp
    - CachePlan
    - OriginPolicy
    - CookiePolicy
    - Conditional
    - Authorizer
    - CsrfConfig
    - RateLimiter
    - NonceSource
    - ConfirmationLedger
    - EffectRequest
    - EffectDecision
    - CspNonce
    - Surface
    - Routes
    - App
    - Ctx
    - RouteResult
    - MethodProperties
    - FormMethod
    - Redirect
    - RedirectKind
    - Teapot
    - SpecialFile
    - SpecialPath
    - SpecialSource
    - OperationsFile
    - CompiledSpecial
    - BytesBody
    - EmptyBody
    - SERVICE_WORKER_PATH
  events: []
data:
  tables: []
commands:
  test: cargo test --all-features
  verify: ./tools/verify.sh
read_first: [MODULE.md, src/lib.rs, src/contract.rs, src/adapter.rs, src/policy.rs, src/asset.rs, src/special.rs]
invariants:
  - id: route.registry.closed
    rule: "Operação fora do registro falha com unmatched.operation e lista de opções, nunca ação padrão."
    test: unknown_path_lists_options
  - id: route.link.internal_only
    rule: "Link interno nasce de RouteSpec e só aceita caminho absoluto interno; URL absoluta, javascript:, data: e travessia são recusados."
    test: link_rejects_absolute_url
  - id: route.headers.canonical
    rule: "CSP, Referrer-Policy, X-Content-Type-Options e frame-ancestors são derivados no adaptador, e o ETag comparado é o ETag emitido."
    test: etag_is_per_url_and_304_keeps_baseline_headers
  - id: route.cookie.declared
    rule: "Set-Cookie só existe para o cookie declarado na política, com __Host-, Secure, HttpOnly, Path=/ e SameSite; sem política, nenhum cookie."
    test: set_cookie_without_policy_is_rejected
  - id: route.authority.before_effect
    rule: "Origem, CSRF, IP e orçamento são checados antes do handler; autorização é por requisição, não por ordem de middleware."
    test: cross_origin_is_rejected_before_effect
  - id: route.conditional.before_use_case
    rule: "If-None-Match é resolvido antes do caso de uso; 304 não executa o handler."
    test: not_modified_skips_the_handler
  - id: route.head.equivalent
    rule: "HEAD executa o handler por padrão e devolve o mesmo status, com corpo vazio; HEAD_STATIC é opt-in."
    test: head_matches_get_status_and_drops_body
  - id: asset.manifest.exact
    rule: "Asset só é servido quando a chave existe no manifesto; caminho desconhecido, com .., segmento vazio ou escape inválido é 404 e nunca vira leitura de disco."
    test: asset_unknown_and_traversal_are_404
  - id: asset.cache.immutable
    rule: "Resposta de asset é pública e imutável: ETag é o hash do conteúdo e o cache não expira; o mesmo byte gera sempre a mesma identidade."
    test: asset_is_served_with_content_identity
  - id: asset.range.single
    rule: "Range responde uma única faixa com Content-Range; multi-faixa é ignorada (200 completo) e início além do conteúdo é 416."
    test: asset_conditional_range_and_head
  - id: route.body.budget
    rule: "O corpo respeita max_events e segura o permit de concorrência até o último frame."
    test: event_budget_ends_the_body
  - id: route.effect.confirmed
    rule: "Efeito consequente só chega ao handler com decisão Confirmed do ledger; sem ledger o boot recusa, e Pending/Denied não executam o handler."
    test: pending_effect_stops_before_the_handler
  - id: route.spec.cross_fields
    rule: "Combinação insegura falha no boot: método seguro com efeito mutante, resposta pública sem prazo nem Last-Modified, cache imutável sem max-age e HEAD estático sem validador."
    test: public_cache_requires_freshness
  - id: route.csrf.exempt
    rule: "Isenção de CSRF é nomeada: exige motivo escrito e allowlist de origem, e nunca vale com cookie de sessão."
    test: csrf_exemption_refuses_session_cookie
  - id: route.test_name
    rule: "O nome de teste deriva do id da operação e ids que colidam depois da sanitização são recusados no registry."
    test: colliding_test_names_are_rejected
  - id: route.untrusted.detected_type
    rule: "Conteúdo de usuário só sai por untrusted::untrusted_file: tipo detectado nos bytes (allowlist fechada), nosniff, CSP sandbox, disposição explícita (inline só para mídia renderizável sem script; documento e zip sempre attachment) e nome do cliente apenas sanitizado."
    test: magic_bytes_are_the_only_source_of_type, documents_download_and_media_is_inline, client_name_is_sanitized_and_extension_comes_from_detected_type
  - id: route.untrusted.active_content
    rule: "HTML, SVG e JavaScript não têm variante detectada: conteúdo ativo nunca é servido pelo caminho de conteúdo de usuário."
    test: active_content_has_no_variant
  - id: route.method.single_source
    rule: "Propriedade de método (safe/idempotent/cacheable) vem de MethodProperties, usada na validação do spec e no Guard; OPTIONS nunca é tratado como inseguro."
    test: method_properties_are_single_source
  - id: route.options.allow_complete
    rule: "OPTIONS sem rota explícita responde 204 com Allow completo (HEAD junto de GET, OPTIONS incluído), e o mesmo Allow aparece no 405; CORS só para origem declarada."
    test: options_is_automatic_with_complete_allow, preflight_answers_only_declared_origin
  - id: route.redirect.typed
    rule: "Redirecionamento é tipo fechado (303/307/308) com Location derivado de RouteSpec e validado como caminho interno, nunca string livre."
    test: redirect_uses_typed_location, redirect_rejects_free_url
  - id: route.retry_after.declared
    rule: "Retry-After de 429 vem da política declarada; nenhum valor é inventado no adaptador."
    test: retry_after_comes_from_policy
  - id: route.auth.challenge
    rule: "Toda resposta 401 carrega o WWW-Authenticate declarado, e rota autenticada sem desafio é recusada no boot."
    test: unauthorized_carries_www_authenticate
  - id: route.form_method.opt_in
    rule: "_method só troca o método semântico em rota que declara FormMethod, só em POST de formulário, e nunca para GET/HEAD/OPTIONS; rota que não declara mantém POST."
    test: form_method_override_is_opt_in_and_semantic, form_method_stays_post_without_declaration
  - id: route.headers.single_writer
    rule: "Cada header de resposta tem um único escritor: a política não duplica o que o handler já definiu."
    test: response_headers_are_written_once
  - id: canonical.single
    rule: "Variante de path (barra final) redireciona 308 para a forma registrada; com origem canônica e redirects ligados, Host divergente redireciona para a canônica."
    test: trailing_slash_redirects_permanently, canonical_host_redirects_only_when_asked
  - id: special.registry.closed
    rule: "Arquivo especial só é servido de SpecialPath; path duplicado falha no boot e well-known desconhecido é 404."
    test: duplicate_special_path_fails_boot
  - id: special.media_type.fixed
    rule: "Content-Type do arquivo especial vem da tabela do path, nunca da extensão do request."
    test: media_type_is_fixed_by_path
  - id: special.cache.revalidated
    rule: "Arquivo especial em path fixo usa ETag do conteúdo e revalidação curta, nunca immutable; HEAD equivale."
    test: special_files_are_served_from_registry
  - id: sitemap.derived
    rule: "Sitemap projeta só operações INDEXABLE de path concreto, em URL absoluta, e exige origem canônica."
    test: sitemap_projects_indexable_operations, sitemap_requires_origin
  - id: sw.revalidated
    rule: "/sw.js é path fixo com cache revalidável e nunca immutable."
    test: service_worker_is_revalidated
  - id: hint.http_public_only
    rule: "Link rel=preload só aponta para asset estático servido pelo app, e Speculation Rules só em operação pública."
    test: preload_link_only_for_static_asset, speculation_rules_header_is_declared
  - id: teapot.opt_in
    rule: "418 só existe como operação registrada: corpo constante, sem identidade, sem redirect, sem variante de 404/405."
    test: teapot_is_a_normal_route
  - id: route.axum.escape
    rule: "O axum cru só sai por uma única fuga explícita (into_axum); o caminho sancionado é serve ou os métodos tipados de Routes."
    test: security_headers_cover_route_and_fallback
---

# Roteamento seguro e tipado

Adaptador verificável do contrato AIOA sobre `axum`/`matchit`: operação nomeada e fechada,
validação antes do efeito, autoridade por requisição e projeções derivadas do mesmo registro.
O contrato não conhece `axum`; a projeção vive atrás da feature `axum-adapter`.

## Estado

- Enforced: registry fechado, origem/CSRF/IP antes do handler, `Set-Cookie` declarado, validador
  por URL, `HEAD` equivalente, orçamento de eventos e concorrência até o fim do corpo, CSP tipada
  com nonce entregue ao handler, `link` validado, efeito consequente só com ledger de confirmação,
  `OPTIONS`/`Allow` automáticos, redirects tipados, `Retry-After` e `WWW-Authenticate` declarados,
  `_method` opt-in, arquivos especiais em registro fechado, `/sw.js` revalidado, teapot opt-in.
- Not enforced (limite conhecido): o primeiro extractor do handler ser `R::Params`. `axum::Handler`
  não expõe a aridade antes da inferência, então `Path<String>` ainda compila; a restrição exige
  reimplementar o despacho do `axum` ou um lint de consumidor. `RouteSpec::Body` e `Output` são
  projeções declaradas, não verificadas no `mount`.
- Sem `index.json`, golden ou sidecar: são derivados do CLI AIOA (`auy gen`), que não existe neste
  ambiente. Não são editados à mão.
- Sem `ctx`: o comando de contexto pertence ao CLI AIOA, ausente aqui.

## Como mudar
- Nova operação: `RouteSpec` com newtypes, orçamento e política declarados; link gerado pelo tipo.
- Nova propriedade de método: `MethodProperties` é a única fonte; nunca repetir `matches!`.
- Novo arquivo especial: variante de `SpecialPath` com `MediaType` fixo; bytes do build, nunca disco.
- Novo redirecionamento: `RedirectKind`, com `Location` sempre de `RouteSpec`/`PathParams`.
- Novo header: política canônica no adaptador, ADR com população afetada e teste de ordem/golden.
- Nova regra de cache: `public.cache` no manifesto do módulo consumidor; router apenas deriva
  `ETag`/`Vary` e nunca inventa validador para resposta privada.

## Não fazer
- Não criar DSL de path, roteador próprio, `Response` própria ou `IntoResponse` paralelo.
- Não usar autorização global por ordem de registro; autoridade é por requisição.
- Não aceitar parâmetro como destino, URL livre, `javascript:`/`data:` ou cookie escolhido pelo request.
- Não esconder endpoint: toda operação registrada é chamável e passa por política declarada.
