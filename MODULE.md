---
id: route
token: route-spec
name: Roteamento seguro e tipado
owner: auy-router
summary: Projeta operações em rotas tipadas, links internos validados e headers/cookies canônicos sobre axum.
adoption: critical
waivers: []
public:
  contracts: [
    BodyDecoder, BodyFuture, RequestBody, RouteRegistry, RouteEntry, ResponsePolicy,
    Body, BodyStream, Request, Response, empty, text, html, RouteError, ErrorEnvelope,
    OperationId, CsrfRoute, ReferrerPolicy, CrossOriginResourcePolicy, SecurityHeaders,
    PathParams, ETag, Asset, AssetVersion, DetectedType, Untrusted, serve_untrusted_stream,
    untrusted_file, AssetKey, AssetSource, Csp, CachePlan, OriginPolicy, CookiePolicy,
    Conditional, ByteRange, RangeDecision, Authorizer, AuthorizerFuture, AuthContext,
    AuthMechanism, Authorization, Grant, CsrfConfig, RateLimiter, NonceSource,
    ConfirmationLedger, ConfirmationFuture, EffectRequest, EffectDecision, CspNonce,
    Surface, Routes, App, Ctx, RouteResult, MethodProperties, FormMethod, route,
    middleware, app, scope, Redirect, RedirectKind, Teapot, SpecialFile, SpecialPath,
    SpecialSource, OperationsFile, CompiledSpecial, BytesBody, EmptyBody, SERVICE_WORKER_PATH,
    Deserialize, decode_path, ASSET_CACHE, versioned_cache, IpPolicy, IpPolicySet,
    TrustedProxies, client_ip, RateKey, RateLimitPolicy, Visibility, media_type, SameSite,
    AuthRequirement, Budget, EffectClass, Project, RouteSpec, link, ToolDescriptor,
    WebMcpForm, AgentEvent, RangeSpec, apply_range, evaluate_conditional,
    evaluate_conditional_representation, evaluate_range, parse_range,
    unsatisfiable_content_range, cookie_value, validate_response_cookie, SecurityValues,
    cache_control, origin_allowed, canonical, SPECIAL_CACHE, SPECIAL_OPERATION, compile,
    BODY, Disposition, serve_untrusted, ClientIp, ErasedMiddleware, RouteMeta, TypedRoute,
    route_meta_conflict, route_op_conflict, Field, MultipartError, MultipartStream,
    MultipartFuture, FromMultipart, TextFields, decode, field_error
  ]
  events: []
data:
  tables: []
commands:
  test: cargo test --all-features --locked
  verify: ./tools/verify.sh
  context: ./tools/verify.sh --json
  bench: cargo bench --bench overhead
read_first: [MODULE.md, src/lib.rs, src/contract/mod.rs, src/adapter/mod.rs, src/policy/mod.rs]
invariants:
  - id: route.registry.closed
    rule: "Operação fora do registro falha com unmatched.operation e lista de opções, nunca ação padrão."
    test: unknown_path_lists_options
    oracle: derived
    counterexample: "GET /pagamento/novo fora do registry responde 404 genérico, sem unmatched.operation nem opções."
  - id: route.link.internal_only
    rule: "Link interno nasce de RouteSpec e só aceita caminho absoluto interno; URL absoluta, javascript:, data: e travessia são recusados."
    test: link_rejects_absolute_url
    oracle: derived
    counterexample: "Link gerado para https://externo.example/x, javascript:alert(1), data:text/html ou ../fora."
  - id: route.headers.canonical
    rule: "CSP, Referrer-Policy, X-Content-Type-Options e frame-ancestors são derivados no adaptador, e o ETag comparado é o ETag emitido."
    test: etag_is_per_url_and_304_keeps_baseline_headers
    oracle: derived
    counterexample: "Resposta 304 sem Content-Security-Policy, ou com o ETag de outra URL."
  - id: route.security.route_policy
    rule: "Referrer-Policy e CORP declarados na rota vencem o handler e o default do app em sucesso e erro; handler não enfraquece o baseline."
    test: capability_route_skips_csrf_and_applies_route_policies
    oracle: derived
    counterexample: "Handler escreve Referrer-Policy unsafe-url/CORP same-origin e a resposta mantém o valor; erro da rota perde no-referrer."
  - id: route.cookie.declared
    rule: "Set-Cookie só existe para cookie declarado em COOKIE/COOKIES, com __Host-, Secure, HttpOnly, Path=/ e SameSite; nome duplicado falha no boot; cookie transitório exige Max-Age dentro do prazo; Max-Age=0 permite deleção."
    test: set_cookie_without_policy_is_rejected, multiple_and_transient_cookies_are_validated_and_deletion_is_allowed, transient_cookie_beyond_declared_prazo_is_rejected, duplicate_cookie_declarations_are_rejected_at_boot
    oracle: derived
    counterexample: "Set-Cookie: sid=...; Path=/ sem __Host-/Secure, cookie theme fora da política, Max-Age acima do declarado ou dois cookies com o mesmo nome no manifesto."
  - id: route.authority.before_effect
    rule: "Origem, CSRF, IP e orçamento são checados antes do handler; autorização é por requisição, não por ordem de middleware."
    test: cross_origin_is_rejected_before_effect
    oracle: derived
    counterexample: "POST cross-origin com CSRF inválido ainda executa o handler e grava no ledger."
  - id: route.conditional.before_use_case
    rule: "If-None-Match é resolvido antes do caso de uso; 304 não executa o handler."
    test: not_modified_skips_the_handler
    oracle: derived
    counterexample: "If-None-Match igual ao ETag chega ao handler e consulta o banco antes do 304."
  - id: route.head.equivalent
    rule: "HEAD executa o handler por padrão e devolve o mesmo status, com corpo vazio; HEAD_STATIC é opt-in."
    test: head_matches_get_status_and_drops_body
    oracle: derived
    counterexample: "HEAD devolve corpo, ou responde 405 quando GET registrado responde 200."
  - id: asset.manifest.exact
    rule: "Asset só é servido quando a chave existe no manifesto; caminho desconhecido, com .., segmento vazio ou escape inválido é 404 e nunca vira leitura de disco."
    test: asset_unknown_and_traversal_are_404
    oracle: derived
    counterexample: "GET /assets/../segredo.txt ou /assets/chave-ausente.css serve arquivo do disco."
  - id: asset.cache.immutable
    rule: "Sem `AssetVersion`, `CachePlan::public` limita-se a 86400 s e falha acima disso em compilação; com hash canônico (`AssetVersion::from_bytes`/`from_digest`), `CachePlan::asset`/`versioned_cache` permitem 1 ano imutável (`public, max-age=31536000, immutable`) e a URL precisa do `?v=` exato."
    test: unversioned_asset_is_not_served, etag_is_content_identity
    counterexample: "CachePlan::public com 90000 s, struct literal de consumidor com immutable=true, ou CSS trocado na mesma URL com `max-age=31536000`: os dois primeiros são recusados em compilação; o terceiro recebe `404` porque o `?v=` não casa."
  - id: asset.range.single
    rule: "`evaluate_range`/`ByteRange` respondem uma única faixa com Content-Range; multi-faixa e If-Range divergente devolvem 200, e início além do conteúdo é 416 com `unsatisfiable_content_range`."
    test: asset_conditional_range_and_head
    oracle: derived
    counterexample: "Range bytes=0-1,5-6 devolve 206 parcial, ou bytes=99999- devolve 200."
  - id: route.body.budget
    rule: "O corpo respeita max_events e segura o permit de concorrência até o último frame."
    test: event_budget_ends_the_body
    oracle: derived
    counterexample: "Stream com 11 eventos quando max_events=10 continua gerando frames, e o permit cai antes do último."
  - id: route.effect.confirmed
    rule: "Efeito consequente só chega ao handler com decisão Confirmed do ledger; sem ledger o boot recusa, e Pending/Denied não executam o handler."
    test: pending_effect_stops_before_the_handler
    oracle: derived
    counterexample: "POST com decisão Pending, ou sem ledger, chega ao handler e dispara o efeito."
  - id: route.effect.granted
    rule: "EffectRequest carrega EffectClass, headers e Grant verificado; ConfirmationLedger decide de forma assíncrona (decide_async) sem esconder o vínculo com o ator."
    test: async_effect_ledger_receives_effect_and_verified_grant
    oracle: derived
    counterexample: "Ledger recebe só operação/path e libera confirmação de outro sujeito, ou decide síncrono bloqueando o executor."
  - id: route.auth.async_grant
    rule: "Authorizer::decide é assíncrono e devolve Authorization com AuthMechanism; o adaptador sela Grant com contexto opaco para Ctx::authorization/authorization_context; Bearer verificado dispensa CSRF sem cookie."
    test: async_bearer_grant_skips_csrf_and_reaches_handler_with_context
    oracle: derived
    counterexample: "Authorization: Bearer forjado no header dispensa CSRF, ou decide() não entrega o contexto ao handler."
  - id: route.csrf.mechanism
    rule: "`Sec-Fetch-Site: cross-site` e CSRF decidem pelo `AuthMechanism` verificado: `Session` e rotas públicas com cookie continuam exigindo; `Bearer`/`Capability` só dispensam quando o `Grant` vem do `Authorizer` ou a rota declara capability; `Stateless` é pública sem cookie, dispensa CSRF e `Origin` ausente, mas `Sec-Fetch-Site: cross-site` e `Origin` fora da allowlist continuam negados."
    test: cross_site_session_is_denied_after_authorization, cross_site_bearer_grant_skips_fetch_site_and_csrf, cross_site_capability_route_skips_fetch_site_and_csrf, stateless_route_skips_csrf_without_session_and_still_checks_origin
    oracle: derived
    counterexample: "`Authorization: Bearer` forjado, ou POST público cross-site sem Origin/CSRF header, atravessa o gate; sessão cross-site ou stateless cross-site escapa do `Sec-Fetch-Site`."
  - id: route.auth.step_up
    rule: "StepUp/Enrollment/Review do authorizer viram 403 com code auth.step_up_required/auth.enrollment_required/auth.review_required e nunca executam o handler."
    test: step_up_decision_has_stable_error_code_and_never_reaches_handler
    oracle: derived
    counterexample: "Decisão StepUp vira 401 genérico, auth.forbidden e executa o efeito, ou some no envelope."
  - id: route.csrf.form_token
    rule: "CSRF aceita o header configurado ou campo de formulário configurável (default _csrf) em urlencoded/multipart, byte a byte em tempo constante, sem consumir o corpo do handler."
    test: csrf_accepts_urlencoded_and_multipart_form_token, csrf_rejects_form_without_token
    oracle: derived
    counterexample: "Formulário SSR válido é recusado por não mandar header, ou token no corpo é aceito sem casar cookie/sessão."
  - id: route.spec.cross_fields
    rule: "Combinação insegura falha no boot: método seguro com efeito mutante, resposta pública sem prazo nem Last-Modified, cache imutável sem max-age e HEAD estático sem validador."
    test: public_cache_requires_freshness
    oracle: derived
    counterexample: "RouteSpec com AUTH=Public, sem max-age e sem Last-Modified, passa no boot."
  - id: route.csrf.exempt
    rule: "Isenção de CSRF é nomeada: `Exempt` exige motivo e allowlist de origem; `Capability` e `Stateless` exigem motivo, `auth = public` e nenhum cookie de sessão; `Exempt`/`Capability`/`Stateless` nunca valem com cookie de sessão."
    test: csrf_exemption_refuses_session_cookie, csrf_capability_requires_public_auth_without_origin_allowlist, csrf_stateless_requires_public_auth_without_session_cookie
    oracle: derived
    counterexample: "Rota com cookie de sessão e isenção de CSRF sem motivo nem origem aceita POST cross-origin; capability ou stateless com `auth = authenticated` sobe no boot."
  - id: route.test_name
    rule: "O nome de teste deriva do id da operação e ids que colidam depois da sanitização são recusados no registry."
    test: colliding_test_names_are_rejected
    oracle: derived
    counterexample: "user.show e user_show geram o mesmo nome de teste e os dois entram no registry."
  - id: route.untrusted.detected_type
    rule: "Conteúdo de usuário só sai por `untrusted_file`, `Untrusted` ou `serve_untrusted_stream`: tipo detectado nos bytes (allowlist fechada), nosniff, CSP sandbox, disposição explícita, nome sanitizado e `Repr-Digest` da representação completa; stream não recalcula digest."
    test: magic_bytes_are_the_only_source_of_type, documents_download_and_media_is_inline, client_name_is_sanitized_and_extension_comes_from_detected_type, stream_response_keeps_metadata_without_recomputing
    oracle: derived
    counterexample: "Arquivo PDF é servido inline com nome .html escolhido pelo cliente; stream recalcula digest por range; SVG serve como imagem."
  - id: route.untrusted.active_content
    rule: "HTML, SVG e JavaScript não têm variante detectada: conteúdo ativo nunca é servido pelo caminho de conteúdo de usuário."
    test: active_content_has_no_variant
    oracle: derived
    counterexample: "untrusted_file detecta text/html e responde 200 inline com CSP sandbox."
  - id: route.proxy.forwarded
    rule: "`client_ip` lê `Forwarded` da direita para a esquerda antes de `X-Forwarded-For`, só atrás de proxy confiável; `for=` simples, aspas e IPv6 entre colchetes, e `by`/`proto`/`host`/`secret`/`unknown`/obfuscados nunca viram IP."
    test: forwarded_chain_respects_trusted_proxies, forwarded_quoted_and_bracketed_nodes_are_parsed, forwarded_untrusted_peer_and_obfuscated_nodes_are_ignored, forwarded_takes_precedence_over_legacy_xff
    oracle: derived
    counterexample: "Peer não confiável apresenta `Forwarded: for=203.0.113.9` e o router troca o IP do cliente."
  - id: route.cors.declaration
    rule: "CORS deriva de `OriginPolicy`: credenciais, headers legíveis e `cors_allow_headers` só com origem permitida; preflight de método não registrado ou header fora da allowlist mantém `204`/`Allow` sem `Allow-Origin`/`Allow-Methods`/`Allow-Headers`."
    test: cors_credentials_and_readable_headers_follow_the_declaration, preflight_with_unregistered_method_omits_cors_grant, preflight_grants_only_declared_request_headers
    oracle: derived
    counterexample: "Preflight com `Access-Control-Request-Method: DELETE` ou `Access-Control-Request-Headers: x-evil` recebe grant em rota que só registra GET/content-type."
  - id: route.asset.repr_digest
    rule: "Assets e conteúdo não confiável emitem `Repr-Digest: sha-256=:<base64>:` da representação completa, calculado no boot para `Asset`; `206` não troca o digest pelo do range e `Content-Digest` não entra."
    test: etag_is_content_identity, asset_conditional_range_and_head
    oracle: derived
    counterexample: "`206` carrega o hash dos dois bytes pedidos em vez do hash do arquivo inteiro."
  - id: route.headers.consumer
    rule: "`Routes::with_response_headers` valida pares no boot e aplica defaults a todas as respostas com `entry().or_insert()`; baseline, política e headers do handler não são sobrescritos."
    test: global_response_headers_cover_success_error_options_asset_and_304, handler_header_wins_over_global_default, global_response_headers_reject_unsafe_pairs_at_boot
    oracle: derived
    counterexample: "Default global troca `X-Content-Type-Options` ou sobrescreve o `ETag` que o handler já emitiu."
  - id: route.method.single_source
    rule: "Propriedade de método (safe/idempotent/cacheable) vem de MethodProperties, usada na validação do spec e no Guard; OPTIONS nunca é tratado como inseguro."
    test: method_properties_are_single_source
    oracle: derived
    counterexample: "Guard usa matches!(method, GET) em paralelo ao MethodProperties e diverge para OPTIONS."
  - id: route.options.allow_complete
    rule: "OPTIONS sem rota explícita responde 204 com Allow completo (HEAD junto de GET, OPTIONS incluído), e o mesmo Allow aparece no 405; CORS só para origem declarada."
    test: options_is_automatic_with_complete_allow, preflight_answers_only_declared_origin
    oracle: derived
    counterexample: "OPTIONS sem rota responde Allow: GET sem HEAD/OPTIONS, ou 405 com Allow incompleto."
  - id: route.redirect.typed
    rule: "Redirecionamento é tipo fechado (303/307/308) com Location derivado de RouteSpec e validado como caminho interno, nunca string livre."
    test: redirect_uses_typed_location, redirect_rejects_free_url
    oracle: derived
    counterexample: "Location: https://externo.example ou string livre montada com parâmetro do path."
  - id: route.retry_after.declared
    rule: "Retry-After de 429 vem da política declarada; nenhum valor é inventado no adaptador."
    test: retry_after_comes_from_policy
    oracle: derived
    counterexample: "429 com Retry-After: 60 inventado pelo adaptador quando a política não declara prazo."
  - id: route.auth.challenge
    rule: "Toda resposta 401 carrega o WWW-Authenticate declarado, e rota autenticada sem desafio é recusada no boot."
    test: unauthorized_carries_www_authenticate
    oracle: derived
    counterexample: "401 sem WWW-Authenticate, ou rota autenticada sem challenge declarado sobe no boot."
  - id: route.form_method.opt_in
    rule: "_method só troca o método semântico em rota que declara FormMethod, só em POST de formulário, e nunca para GET/HEAD/OPTIONS; rota que não declara mantém POST."
    test: form_method_override_is_opt_in_and_semantic, form_method_stays_post_without_declaration
    oracle: derived
    counterexample: "POST com _method=DELETE em rota sem FormMethod troca o método; GET com _method vira PUT."
  - id: route.headers.single_writer
    rule: "Cada header de resposta tem um único escritor: a política não duplica o que o handler já definiu."
    test: response_headers_are_written_once
    oracle: derived
    counterexample: "Adaptador escreve Cache-Control sobre valor do handler e a resposta sai com dois cabeçalhos."
  - id: canonical.single
    rule: "Variante de path (barra final) redireciona 308 para a forma registrada; com origem canônica e redirects ligados, Host divergente redireciona para a canônica."
    test: trailing_slash_redirects_permanently, canonical_host_redirects_only_when_asked
    oracle: derived
    counterexample: "/rota/ responde 200 sem redirect, ou Host divergente é servido sem redirect com origem canônica."
  - id: special.registry.closed
    rule: "Arquivo especial só é servido de SpecialPath; path duplicado falha no boot e well-known desconhecido é 404."
    test: duplicate_special_path_fails_boot
    oracle: derived
    counterexample: "Dois SpecialPath com o mesmo path entram no boot; /.well-known/desconhecido serve arquivo."
  - id: special.media_type.fixed
    rule: "Content-Type do arquivo especial vem da tabela do path, nunca da extensão do request."
    test: media_type_is_fixed_by_path
    oracle: derived
    counterexample: "GET /robots.txt?format=html devolve Content-Type: text/html por causa da extensão."
  - id: special.cache.revalidated
    rule: "Arquivo especial em path fixo usa ETag do conteúdo e revalidação curta, nunca immutable; HEAD equivale."
    test: special_files_are_served_from_registry
    oracle: derived
    counterexample: "/robots.txt sai com Cache-Control: public, max-age=31536000, immutable."
  - id: sitemap.derived
    rule: "Sitemap projeta só operações INDEXABLE de path concreto, em URL absoluta, e exige origem canônica."
    test: sitemap_projects_indexable_operations, sitemap_requires_origin
    oracle: derived
    counterexample: "Sitemap inclui rota autenticada, ou emite URL relativa sem origem canônica declarada."
  - id: sw.revalidated
    rule: "/sw.js é path fixo com cache revalidável e nunca immutable."
    test: service_worker_is_revalidated
    oracle: derived
    counterexample: "/sw.js sai com immutable, ou sem ETag."
  - id: hint.http_public_only
    rule: "Link rel=preload só aponta para asset estático servido pelo app, e Speculation Rules só em operação pública."
    test: preload_link_only_for_static_asset, speculation_rules_header_is_declared
    oracle: derived
    counterexample: "Link rel=preload aponta para rota autenticada, ou Speculation Rules aparece em operação privada."
  - id: teapot.opt_in
    rule: "418 só existe como operação registrada: corpo constante, sem identidade, sem redirect, sem variante de 404/405."
    test: teapot_is_a_normal_route
    oracle: derived
    counterexample: "Fallback de 404/405 devolve 418 com corpo de erro ou Location."
  - id: route.axum.escape
    rule: "App é a única superfície de entrega: serve e Service<Request> usam o mesmo roteador fechado; não há fuga pública para Router cru."
    test: security_headers_cover_route_and_fallback
    oracle: derived
    counterexample: "Camada de autorização aplicada fora do App cobre só algumas rotas e ignora a política."
  - id: route.obs.function_timing
    rule: "Decisão de rota instrumentada emite span DEBUG com elapsed_ns da costura de relógio, sem capturar argumentos da requisição."
    test: obs.instrument.elapsed_ns
    oracle: derived
    counterexample: "Span de decisão de rota sai em INFO com user_id, ou em DEBUG sem elapsed_ns."
  - id: route.body.deserializable
    rule: "RouteSpec::Body é DeserializeOwned; corpo sem Deserialize falha na compilação."
    test: body_not_deserializable
    oracle: derived
    counterexample: "RouteSpec com Body = std::net::TcpStream compila."
  - id: route.body.decoder
    rule: "BODY_DECODER é opcional; quando presente recebe cabeça, stream e limite, e substitui apenas o decoder daquela operação."
    test: body_decoder_is_used
    oracle: derived
    counterexample: "Decoder customizado é ignorado ou altera a decodificação padrão das outras rotas."
  - id: route.body.stream
    rule: "Ctx::body_stream expõe frames sem bufferizar; os bytes dos frames descontam do total BUDGET.body_bytes e o excesso devolve BodyTooLarge/413, encerrando o stream."
    test: body_stream_yields_frames, body_stream_enforces_route_budget
    oracle: derived
    counterexample: "Stream exige mount_raw, carrega o corpo inteiro em memória antes do handler ou aceita frame acima de body_bytes."
  - id: route.ctx.rejection
    rule: "Ctx<R> só é extractor quando a rejeição de R::Params converte em RouteError."
    test: ctx_rejection_not_route_error
    oracle: derived
    counterexample: "Ctx<R> compila com Params cuja rejeição não converte em RouteError."
  - id: route.spec.method_required
    rule: "METHOD é item obrigatório de RouteSpec; nenhum default silencioso de verbo."
    test: missing_method
    oracle: derived
    counterexample: "RouteSpec sem METHOD compila e usa GET implícito."
  - id: route.output.projected
    rule: "RouteSpec::Output implementa Project; saída arbitrária não compila."
    test: output_not_project
    oracle: derived
    counterexample: "RouteSpec com Output = Vec<u8> compila sem implementar Project."
  - id: route.params.typed
    rule: "RouteSpec::Params implementa PathParams; String/HashMap são recusados."
    test: params_not_typed
    oracle: derived
    counterexample: "RouteSpec com Params = HashMap<String, String> compila e aceita captura arbitrária."
  - id: route.spec.sealed
    rule: "route! só completa tipos selados; Params sem Sealed falha na compilação."
    test: route_requires_sealed
    oracle: derived
    counterexample: "route! aceita Params sem implementar Sealed."
  - id: route.state.clone_bound
    rule: "Estado de Routes::new é Clone + Send + Sync + 'static; estado sem Clone falha na compilação."
    test: routes_new_requires_clone
    oracle: derived
    counterexample: "Routes::new compila com estado Send + Sync que não é Clone."
  - id: route.surface.attribute_only
    rule: "Declaração pública usa #[route], #[middleware], #[app] e scope!; macro_rules antigos não existem, e mount/mount_raw são costuras doc(hidden), não superfície de uso."
    test: legacy_declaration_surface_is_absent
    oracle: derived
    counterexample: "get_route! ainda compila e oferece segunda forma de declarar a mesma operação."
  - id: route.default.closed
    rule: "AUTH default é Authenticated; EFFECT é derivado do método; cache público só é resolvido automaticamente em leitura pública; nenhum atalho desliga autoridade, CSRF ou headers."
    test: safe_defaults_are_closed
    oracle: derived
    counterexample: "#[route(GET, \"/x\", \"a.b\")] compila como Public sem declaração explícita, ou Deserialize desliga CSRF."
  - id: route.registry.compile_time_dedupe
    rule: "scope! recusa método+path duplicados e identificadores de operação repetidos em const, antes do boot."
    test: scope_rejects_duplicate_route_at_compile_time
    oracle: derived
    counterexample: "Duas rotas GET /x no mesmo scope! compilam e só falham em finish()."
  - id: route.no_runtime_path_compiler
    rule: "Sintaxe :id é traduzida em macro para o literal {id} do matchit; nenhum parser ou roteador próprio aparece em runtime."
    test: colon_capture_becomes_matchit_path
    oracle: derived
    counterexample: "O adaptador interpreta :id com regex própria ou link interpola a captura manualmente."
  - id: route.query.multivalue
    rule: "Chave de query repetida devolve todos os valores tipados; ausência é vetor vazio e valor inválido é InvalidRequest."
    test: queries_keep_repeated_values
    oracle: derived
    counterexample: "?tags=A&tags=B devolve apenas A, ou tag inválida entra no handler."
  - id: route.middleware.after_authority
    rule: "Middleware nomeado executa depois de origem/IP/CSRF e da decisão 304, e antes do handler; erro de middleware não executa efeito."
    test: middleware_runs_after_authority_and_before_handler
    oracle: derived
    counterexample: "Middleware com efeito roda antes da checagem de origem ou continua depois de 304."
  - id: route.origin.fail_closed
    rule: "Origin presente e não conversível em str é negado; header ausente mantém o default da política."
    test: non_utf8_origin_is_denied_by_the_gate
    oracle: derived
    counterexample: "Origin com bytes inválidos passa pelo gate e chega ao handler."
  - id: route.origin.owned
    rule: "`with_canonical_origin` aceita `&'static str`, `String` ou `Arc<str>`; `finish()` normaliza esquema/host/porta padrão e recusa path ou host ambíguo uma única vez."
    test: canonical_origin_owned_normalizes_scheme_host_and_default_port_at_finish, canonical_origin_rejects_path_and_lookalike_host
    oracle: derived
    counterexample: "Origem `String` vinda de configuração exige `Box::leak` ou não aplica HSTS/redirect após normalização."
  - id: route.bearer.verified_only
    rule: "Sintaxe Authorization: Bearer não dispensa CSRF; só Authorization::bearer devolvido pelo Authorizer vira Grant verificado e muda a exigência."
    test: bearer_header_is_not_authority_evidence, async_bearer_grant_skips_csrf_and_reaches_handler_with_context
    oracle: derived
    counterexample: "Header bearer forjado em mutação autenticada executa o efeito sem CSRF, ou o Grant verificado não carrega o mecanismo."
  - id: route.middleware.budgeted
    rule: "Middleware roda sob o permit e o timeout da rota, depois de autoridade e do atalho 304."
    test: middleware_runs_under_the_declared_timeout
    oracle: derived
    counterexample: "Middleware pendurado ignora TIMEOUT e não ocupa max_concurrent."
  - id: route.cache.vary_aware
    rule: "Validador de cache inclui Vary e os valores atuais desses headers; HANDLER_CACHE emite Vary e força Cache-Control: no-store em erro/redirect (preservando 304 de revalidação)."
    test: validator_covers_declared_vary_values_in_stable_order, handler_cache_keeps_vary, handler_cache_forces_no_store_on_error_and_redirect
    oracle: derived
    counterexample: "If-None-Match da variante A devolve 304 para a variante B; erro com HANDLER_CACHE herda cache público."
  - id: route.asset.document_response
    rule: "Documento selado com HANDLER_CACHE usa Asset::document_response: ETag/Repr-Digest/Content-Length, 200/304/412 e HEAD derivado sem lógica condicional no consumidor."
    test: document_response_covers_conditional_head_and_digest
    oracle: derived
    counterexample: "Home e página solta reimplementam If-None-Match e esquecem If-Match."
  - id: route.csp.static_scripts
    rule: "CSP `same_origin` usa `Csp::STATIC`: `script-src 'self' 'nonce-...'` sem `strict-dynamic` e `style-src 'self' 'unsafe-inline'`; `csp = CAMINHO` permite hashes por página."
    test: static_csp_allows_same_origin_scripts_without_strict_dynamic
    oracle: derived
    counterexample: "`strict-dynamic` ignora `'self'`, e nonce em `style-src` bloqueia atributos `style` de scripts legados."
  - id: route.error.http_redacted
    rule: "Envelope HTTP não expõe reproduce, hints de boot nem path cru de request; `RouteError::domain(status, ErrorEnvelope)` preserva code/message/status/retryable e o envelope de diagnóstico pode manter reproduce/hint."
    test: http_envelope_does_not_leak_diagnostics_or_path, domain_error_uses_declared_status_and_redacts_http_diagnostics
    oracle: derived
    counterexample: "Resposta 404 contém cargo test interno, 405 ecoa path arbitrário ou erro de domínio vaza reproduce/hint no HTTP."
  - id: route.body.status_canonical
    rule: "Corpo acima do limite é 413 não retryable; mídia não suportada é 415; sintaxe inválida é InvalidRequest."
    test: declared_body_maps_media_size_and_syntax
    oracle: derived
    counterexample: "Corpo acima de body_bytes vira 400 ou 429 retryable."
  - id: route.ctx.extension_typed
    rule: "Ctx expõe leitura tipada de extensões e de valores declarados, sem parts_mut nem mapa mutável."
    test: ctx_reads_middleware_extension
    oracle: derived
    counterexample: "Middleware insere User mas o handler só consegue ler por chave string ou não consegue ler."
  - id: route.ctx.state_typed
    rule: "Ctx lê o estado do app pelo tipo (ctx.state::<S>()) sem expor State do adaptador; tipo divergente devolve None."
    test: ctx_state_header_and_text_response_need_no_axum
    oracle: derived
    counterexample: "Handler precisa de axum::extract::State para ler o estado, ou ctx.state::<Other>() devolve Some."
  - id: route.nonce.redacted
    rule: "Debug de CspNonce não imprime o valor do nonce."
    test: csp_nonce_debug_is_redacted
    oracle: derived
    counterexample: "format!(\"{:?}\", nonce) revela o nonce da resposta."
  - id: route.path.syntax_closed
    rule: "A macro recusa opcionais, regex, catch-all, ?/#, capturas duplicadas e mais de 26 capturas."
    test: unsupported_path_syntax_is_rejected
    oracle: derived
    counterexample: ":[id]? compila e vira literal de matchit impossível ou ambíguo."
  - id: route.middleware.qualified
    rule: "Paths qualificados em middleware = [a::b] resoluem para o wrapper gerado no módulo a."
    test: qualified_middleware_path_resolves
    oracle: derived
    counterexample: "auth::check procura __router_auy_middleware_check no módulo do chamador."
  - id: route.app.global_middleware
    rule: "#[app(middleware = [...])] aplica middleware global antes do despacho e fecha com Ok quando há rotas."
    test: app_global_middleware_runs_once
    oracle: derived
    counterexample: "finish() falha com UnsafeManifest por configuração depois do mount."
  - id: route.validation.before_effect
    rule: "Quando body/query são declarados, o adaptador os valida antes do handler e expõe valores tipados pelo Ctx."
    test: declared_body_query_are_validated_before_handler
    oracle: derived
    counterexample: "Payload inválido chega ao handler e grava no ledger."
  - id: route.output.declared
    rule: "output = T é projetado via Project antes da resposta, mantendo RouteResult como única assinatura de montagem."
    test: declared_output_is_projected
    oracle: derived
    counterexample: "Registry registra Response mas o handler devolve um DTO não projetado."
---
> Documentação derivada: [`README.md`](README.md), [`USAGE.md`](USAGE.md), [`SKILL.md`](SKILL.md),
> [`llms.txt`](llms.txt) e [`llms-full.txt`](llms-full.txt). Em conflito, este manifesto vence.

# Roteamento seguro e tipado

Adaptador verificável do contrato AIOA sobre `axum`/`matchit`: operação nomeada e fechada, validação antes do efeito, autoridade por requisição e projeções derivadas do mesmo registro. O contrato não conhece `axum`; a projeção vive atrás da feature `axum-adapter`.

## Superfície

- **Entrada/contexto:** `#[app]` decora uma função construtora; `scope! { state, with, routes }` monta o registry e `#[app]` chama `finish() -> Result<App, RouteError>`; `Ctx<R>` é o extractor tipado, sempre o único argumento do handler gerado por `#[route]`, e lê o estado por `ctx.state::<S>()`, headers por `ctx.header("name")` e corpo em stream por `ctx.body_stream()` (`BodyStream`, com `.next().await`).
- **Entrega/headers/documentos:** `App` implementa `Service<Request>` (`App::serve` é conveniência); `Response<Body>` é a resposta canônica e `response::{empty, text, html}` constroem `200 OK` sem resposta própria nem `IntoResponse` paralelo; `mount`/`mount_raw` são costuras `doc(hidden)` para a macro e testes; `Routes::with_response_headers([...])` antes de `mount` fornece defaults validados no boot (handler livre para devolver `Response` e, com `HANDLER_CACHE`, dono dos headers de representação); com `HANDLER_CACHE`, `Asset::document_response(ctx.method(), ctx.headers())` produz `200`/`304`/`412`, `HEAD` sem corpo e os headers de representação, e assets montados só saem com cache imutável quando a URL traz o `AssetVersion` exato gerado por `Asset::versioned_url()`, com URL divergente `404`; `#[route]` exige METHOD, infere o handler do último segmento de OP e resolve defaults fechados, `scope!` prova duplicidade em const antes do boot e `with:` configura o builder antes de qualquer mount.

## Estado

- Enforced: registry fechado, origem/CSRF/IP antes do handler, `Set-Cookie` declarado, validador por URL, `HEAD` equivalente, orçamento de eventos e concorrência até o fim do corpo, CSP tipada com nonce entregue ao handler, `link` validado, efeito consequente só com ledger de confirmação, `OPTIONS`/`Allow` automáticos, redirects tipados, `Retry-After` e `WWW-Authenticate` declarados, `_method` opt-in, arquivos especiais em registro fechado, `/sw.js` revalidado, teapot opt-in. Not enforced (limite conhecido): o primeiro extractor do handler ser `R::Params` — `axum::Handler` não expõe a aridade antes da inferência, então `Path<String>` ainda compila; a restrição exige reimplementar o despacho do `axum` ou um lint de consumidor. `Body`, `Query` e `Output` são declarados em `RouteSpec` e decodificados/projetados pelo adaptador antes do handler e da resposta. Sem `index.json`, golden/sidecar ou `ctx` do CLI AIOA (`auy gen` ausente): derivados não são editados à mão; `commands.context` é `./tools/verify.sh --json` (catálogo de gates, não `ctx --brief`), e as oito perguntas/orçamento seguem `not_run` (dono `auy-router`).

## Estado de publicação

- `0.1.0` é base histórica não publicada; `0.2.0` e `0.2.1` foram publicadas no crates.io em 2026-12-21 (superfície v2 e consumo sem `axum`); `0.3.0` foi publicada em 2026-12-22 (storage/capabilities e CORS allowlist); `0.4.0` foi publicada em 2026-12-22 (autorização assíncrona com grant contextual, CSRF de formulário e cookies de auth); `0.5.0` é esta árvore (tag `v0.5.0`, upload pelo job de tag do CI) e adiciona origem canônica com dono, erros de domínio e CSRF stateless. Grafo folha → raiz: `commons-auy`, `router-auy-macros`, `router-auy`; o companion `router-auy-macros 0.5.0` precisa estar no registry antes da superfície, então `pkg.check`/`pkg.dry_run` ficam `not_run` até publicar o companion; procedimento em [`docs/ops/README.md`](docs/ops/README.md). Evidência do medido e do não medido em [`docs/evidence/README.md`](docs/evidence/README.md).

## Contratos: origem e posse
- `pub use` de `commons_auy`: `contract::Visibility` é `pub use commons_auy::cache::CacheClass as Visibility` (o enum local foi removido); `CacheClass` continua nomeado no crate de origem; `spec::digest` entra em `asset.rs` por `use` interno para o hash do manifesto (não é superfície pública) e `diagnostic::Code::try_new` valida códigos só no teste de `error.rs` e também não é reexportado. Próprios do router: `RouteSpec`, `RouteRegistry`, `RouteEntry`, `OperationId`, `PathParams`, `sealed::Sealed`, `Routes`, `App`, `Ctx`, `RouteResult`, `ResponsePolicy`, `CookiePolicy`, `Csp`, `CachePlan`, `ETag`, `Authorizer`, `CsrfConfig`, `RateLimiter`, `NonceSource`, `ConfirmationLedger`, `EffectRequest`/`EffectDecision`, `Asset`/`AssetKey`/`AssetSource`/`AssetVersion`, `Redirect`, `Teapot` e `SpecialFile` — são decisão de rota, autoridade por requisição e projeção `axum`, que não existem em `commons_auy`; só a política de cache reutilizável (`Visibility`/`CacheClass`) foi absorvida.

## Telemetria
`route.obs.function_timing` exige span DEBUG com `elapsed_ns` da costura `commons_auy::telemetry`, sem capturar argumentos de request. Os gates `obs.instrument.coverage`, `skip_all`, `targets` e `elapsed_ns` passam com os testes em `tests/observability.rs`, `tests/telemetry_timing.rs` e `tests/telemetry_zero_cost.rs`; a cobertura por função permanece `not_measured`.

## Gates ausentes e pendências
- `./tools/verify.sh` (sem `--strict`) é o gate local disponível: falhas acumuladas e `not_run` com dono e `required_at`. `--strict` promove esses `not_run` a falha e hoje encerra `false` por desenho; não é usado como selo de pronto. `size.file_length` é gate executável: `tools/check-file-length.sh` falha qualquer arquivo editável acima de 500 linhas, inclusive testes, exemplos e documentação; gerados e lockfiles ficam de fora. `doc.structure` também recusa `README.md` acima de 60 linhas. Decisão em [ADR 0012](docs/adr/0012-limite-de-500-linhas-por-arquivo.md).
- `csp = inline` (`Csp::INLINE`) e cache com hash canônico (`CachePlan::asset`/`ASSET_CACHE`, teto 86400 s sem hash; macro recusa prazo maior) seguem ADR 0013/0014 e `docs/17`. Corpo em stream por `Ctx::body_stream()` e decoder por rota via `RouteSpec::BODY_DECODER`/`#[route(body_decoder = ...)]`; `multipart` é companion opcional; `BUDGET.body_bytes` (default 1 MB) é aplicado por `DefaultBodyLimit::max` antes da extração e descontado acumuladamente dos frames no `BodyStream`; excesso é `413`. Decisão em [ADR 0015](docs/adr/0015-corpo-em-stream-e-decoder-extensivel.md); cobertura em `body_stream_yields_frames`, `body_stream_enforces_route_budget`, `body_decoder_is_used` e testes multipart de budget.
- Gate de módulo/golden/CLI e `OperationId` local: `not_run` (dono `auy-router`; CLI AIOA ausente; `OperationId` precisa de ADR e construtor `const` em `commons_auy::operation` antes de reexport). **0.2.0** resolveu atalhos de macro com autoridade implícita ([ADR 0004](docs/adr/0004-superficie-v2-atributos.md)); `axum-adapter` é feature opcional: `--no-default-features` remove macros, adaptador, `Ctx` e `serve` (validar com `cargo check -p router-auy --no-default-features`).

## Como mudar
- Nova operação: `#[route]` com newtype de parâmetros e política declarada; handler com `Ctx<R>`; link gerado pelo tipo. Nova propriedade de método: `MethodProperties` é a única fonte; nunca repetir `matches!`. Novo arquivo especial: variante de `SpecialPath` com `MediaType` fixo; bytes do build, nunca disco. Novo redirecionamento: `RedirectKind`, com `Location` sempre de `RouteSpec`/`PathParams`.
- Novo header: política canônica no adaptador, ADR com população afetada e teste de ordem/golden; header operacional via `with_response_headers`, baseline protegido e handler prevalece. Nova regra de cache: `public.cache` no manifesto do módulo consumidor; o router gera `AssetVersion` para assets e deriva `ETag`/`Vary` para respostas, sem inventar validador para resposta privada.

## Não fazer
- Não criar DSL de path, roteador próprio, `Response` própria ou `IntoResponse` paralelo; não usar autorização global por ordem de registro (autoridade é por requisição); não aceitar parâmetro como destino, URL livre, `javascript:`/`data:` ou cookie escolhido pelo request; não esconder endpoint — toda operação registrada é chamável e passa por política declarada.
