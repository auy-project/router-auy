use super::*;

impl<S> Routes<S> {
    #[expect(
        clippy::too_many_lines,
        clippy::excessive_nesting,
        reason = "montagem e handler são uma sequência linear de validação"
    )]
    pub(crate) fn mount_operation<R, H, T>(mut self, handler: H) -> Self
    where
        R: RouteSpec,
        H: Handler<T, S>,
        T: 'static,
        S: Clone + Send + Sync + 'static,
    {
        self.mounted = true;
        let pending = core::mem::take(&mut self.route_middleware);
        let middleware: Arc<[ErasedMiddleware]> =
            self.middleware.iter().copied().chain(pending).collect();
        let entry = match RouteEntry::from_spec::<R>() {
            Ok(entry) => Arc::new(entry),
            Err(error) => {
                self.errors.push(error);
                return self;
            }
        };

        let method = R::METHOD;
        let path = R::Params::PATH;
        let conflicts = self.methods.iter().find(|(seen_method, seen_path, _)| {
            seen_path == path
                && (*seen_method == method
                    || (*seen_method == Method::GET && method == Method::HEAD)
                    || (*seen_method == Method::HEAD && method == Method::GET))
        });
        if let Some((_, _, with)) = conflicts {
            self.errors.push(RouteError::RouteConflict {
                method,
                path: path.into(),
                with: *with,
            });
            return self;
        }
        if self.paths.insert(path) && self.matcher.insert(path, ()).is_err() {
            // Descobre a rota que de fato conflita tentando cada path já registrado
            // num matcher novo: só acontece no boot e no caminho de erro.
            let mut with = R::OP;
            for (owner_path, op) in &self.path_owners {
                let mut probe = matchit::Router::new();
                if probe.insert(*owner_path, ()).is_ok() && probe.insert(path, ()).is_err() {
                    with = *op;
                    break;
                }
            }
            self.errors.push(RouteError::RouteConflict {
                method,
                path: path.into(),
                with,
            });
            return self;
        }
        self.path_owners.insert(path, R::OP);
        self.methods.push((method.clone(), path.to_owned(), R::OP));

        let Ok(filter) = MethodFilter::try_from(method) else {
            self.errors.push(RouteError::PolicyMismatch {
                op: R::OP,
                reason: "método sem MethodFilter",
            });
            return self;
        };
        let filter = if R::METHOD == Method::GET {
            filter.or(MethodFilter::HEAD)
        } else {
            filter
        };

        let runtime = Arc::new(RouteRuntime {
            entry: Arc::clone(&entry),
            ports: RoutePorts {
                authorizer: self.authorizer.clone(),
                csrf: self.csrf.clone(),
                trusted: self.trusted.clone(),
                ip_policy: self.ip_policy.clone(),
                rate_limit: self.rate_limit,
                rate_limiter: self.rate_limiter.clone(),
                nonce: self.nonce.clone(),
                confirmation: self.confirmation.clone(),
                confirmation_header: self.confirmation_header,
                canonical_origin: self.canonical_origin,
                auth_challenge: self.auth_challenge,
            },
            security: Arc::new(self.security.to_headers(self.canonical_origin)),
            semaphore: Arc::new(Semaphore::new(R::BUDGET.max_concurrent)),
            middleware,
            inner: handler.layer(DefaultBodyLimit::max(R::BUDGET.body_bytes)),
        });
        let wrapped = move |State(state): State<S>, mut request: Request| {
            let runtime = Arc::clone(&runtime);
            async move {
                let entry = Arc::clone(&runtime.entry);
                let security = Arc::clone(&runtime.security);
                let middleware = Arc::clone(&runtime.middleware);
                let auth_challenge = runtime.ports.auth_challenge;
                let gate = RequestGate::new(&runtime.ports, &entry);
                // Ordem de confiança: origem, IP, limites e CSRF antes de ler o
                // corpo. O override só permite PUT/PATCH/DELETE (nunca métodos
                // seguros), então `is_safe` é o mesmo antes e depois dele;
                // autoridade e confirmação vêm depois porque leem o método efetivo.
                let ip = match gate.check(&mut request) {
                    Ok(ip) => ip,
                    Err(response) => {
                        return with_canonical_security(response, Some(&security), auth_challenge);
                    }
                };
                if let Err(error) = crate::form_method::apply(
                    &mut request,
                    entry.form_method(),
                    entry.budget().body_bytes,
                )
                .await
                {
                    return with_canonical_security(
                        error.into_response(),
                        Some(&security),
                        auth_challenge,
                    );
                }
                if let Err(response) = gate.authorize(&mut request, ip) {
                    return with_canonical_security(response, Some(&security), auth_challenge);
                }

                let validator = entry
                    .policy()
                    .validator_for(request.uri(), request.headers());
                if !entry.policy().handler_cache()
                    && let Err(response) = pre_conditional(&entry, &request, validator.as_ref())
                {
                    return with_canonical_security(response, Some(&security), auth_challenge);
                }

                let is_head = request.method() == Method::HEAD;
                let static_head = is_head && entry.head_static() && !entry.policy().handler_cache();

                let Ok(permit) = runtime.semaphore.clone().try_acquire_owned() else {
                    return with_canonical_security(
                        RouteError::LimitExceeded {
                            limit: "concurrency",
                            retry_after: None,
                        }
                        .into_response(),
                        Some(&security),
                        auth_challenge,
                    );
                };

                let mut nonce = None;
                let mut response = if static_head {
                    drop(permit);
                    Response::new(axum::body::Body::empty())
                } else {
                    let run = async {
                        if let Err(error) =
                            auy_trace_result!(internal, "route", "route.middleware.apply", {
                                apply_middleware(&middleware, &mut request).await
                            })
                        {
                            return with_canonical_security(
                                error.into_response(),
                                Some(&security),
                                auth_challenge,
                            );
                        }
                        match decode_declared::<R>(request, entry.budget().body_bytes).await {
                            Ok(decoded) => request = decoded,
                            Err(error) => {
                                return with_canonical_security(
                                    error.into_response(),
                                    Some(&security),
                                    auth_challenge,
                                );
                            }
                        }
                        nonce = match response_nonce(&entry, runtime.ports.nonce.as_ref()) {
                            Ok(nonce) => nonce,
                            Err(response) => {
                                return with_canonical_security(
                                    response,
                                    Some(&security),
                                    auth_challenge,
                                );
                            }
                        };
                        if let Some(nonce) = &nonce {
                            request.extensions_mut().insert(CspNonce(Arc::clone(nonce)));
                        }
                        runtime.inner.clone().call(request, state).await
                    };
                    let response = match entry.timeout() {
                        Some(duration) => execute(duration, run).await,
                        None => run.await,
                    };
                    bound_response(response, permit, is_head, entry.budget().max_events)
                };

                if let Err(error) =
                    entry
                        .policy()
                        .apply(&mut response, nonce.as_deref(), validator.as_ref())
                {
                    return with_canonical_security(
                        error.into_response(),
                        Some(&security),
                        auth_challenge,
                    );
                }
                let mut response = with_applied_security(response, Some(&security), auth_challenge);
                if response.status().is_success()
                    && let Some(rules) = entry.speculation_rules()
                    && let Ok(value) = HeaderValue::from_str(&format!("\"{rules}\""))
                {
                    response
                        .headers_mut()
                        .entry("speculation-rules")
                        .or_insert(value);
                }
                response
            }
        };

        self.router = self.router.route(path, on(filter, wrapped));
        self.entries.push((*entry).clone());
        self
    }

    /// Monta uma superfície de assets estáticos sob `prefix`.
    ///
    /// `prefix` começa com `/` e não termina com `/`, exceto `/`, que monta na raiz;
    /// a chave é o caminho decodificado sob ele. A política é fixa: `GET`/`HEAD`,
    /// `ETag` do conteúdo, cache imutável, `Range` de uma faixa, sem cookie e sem
    /// autoridade. Assets não entram no registry de operações porque não têm
    /// handler, autoridade nem orçamento.
    ///
    /// Como [`Routes::mount`], chamar `assets` fecha a configuração do app.
    pub fn assets(mut self, prefix: &'static str, source: impl AssetSource) -> Self
    where
        S: Clone + Send + Sync + 'static,
    {
        auy_trace!(public, "route", "route.assets", {
            self.mounted = true;
            let prefix = match prefix {
                "/" => "",
                prefix
                    if prefix.starts_with('/')
                        && !prefix.ends_with('/')
                        && !prefix.contains(['{', '}', '*', '%', '\\']) =>
                {
                    prefix
                }
                _ => {
                    self.errors.push(RouteError::InvalidRequest {
                        reason: "prefixo de asset inválido",
                    });
                    return self;
                }
            };
            let pattern = if prefix.is_empty() {
                String::from("/{*path}")
            } else {
                format!("{prefix}/{{*path}}")
            };
            if self.matcher.insert(pattern.as_str(), ()).is_err() {
                let mut with = OperationId::from_static("asset_mount");
                for (owner_path, op) in &self.path_owners {
                    let mut probe = matchit::Router::new();
                    if probe.insert(*owner_path, ()).is_ok()
                        && probe.insert(pattern.as_str(), ()).is_err()
                    {
                        with = *op;
                        break;
                    }
                }
                self.errors.push(RouteError::RouteConflict {
                    method: Method::GET,
                    path: pattern.into(),
                    with,
                });
                return self;
            }
            self.asset_prefixes.push(prefix);
            self.methods.push((
                Method::GET,
                pattern.clone(),
                OperationId::from_static("asset_mount"),
            ));
            let source: Arc<dyn AssetSource> = Arc::new(source);
            let security = Arc::new(self.security.to_headers(self.canonical_origin));
            let handler = move |OriginalUri(uri): OriginalUri,
                                method: Method,
                                headers: HeaderMap| {
                let source = Arc::clone(&source);
                let security = Arc::clone(&security);
                async move {
                    let response = serve_asset(source.as_ref(), prefix, &uri, &headers, &method);
                    with_canonical_security(response, Some(&security), None)
                }
            };
            self.router = self.router.route(&pattern, get(handler));
            self
        })
    }

    /// Registra um arquivo especial (`robots.txt`, `sitemap.xml`, `/.well-known/...`).
    ///
    /// O path vem do enum fechado [`crate::special::SpecialPath`]; os bytes vêm do
    /// build (declarados ou projetados do registry uma única vez no `finish`).
    /// Path duplicado ou já ocupado por operação falha no boot.
    ///
    /// Como [`Routes::mount`], chamar `special` fecha a configuração do app.
    pub fn special(mut self, file: crate::special::SpecialFile) -> Self {
        self.mounted = true;
        self.specials.push(file);
        self
    }

    /// Monta o service worker em [`SERVICE_WORKER_PATH`].
    ///
    /// Path fixo: mudá-lo quebra o registro no navegador. O `Content-Type` vem do
    /// asset e precisa ser `text/javascript`; o cache é revalidação (`no-cache`),
    /// nunca `immutable`, porque o navegador só troca o worker quando os bytes mudam.
    ///
    /// Como [`Routes::mount`], chamar `service_worker` fecha a configuração do app.
    pub fn service_worker(mut self, asset: crate::asset::Asset) -> Self
    where
        S: Clone + Send + Sync + 'static,
    {
        auy_trace!(public, "route", "route.service_worker", {
            self.mounted = true;
            if !asset
                .content_type()
                .as_bytes()
                .starts_with(b"text/javascript")
            {
                self.errors.push(RouteError::InvalidRequest {
                    reason: "service worker precisa ser text/javascript",
                });
                return self;
            }
            let asset = Arc::new(asset);
            let security = Arc::new(self.security.to_headers(self.canonical_origin));
            let handler = move |headers: HeaderMap, method: Method| {
                let asset = Arc::clone(&asset);
                async move {
                    let response = serve_revalidated(&asset, &method, &headers, WORKER_CACHE);
                    with_canonical_security(response, Some(&security), None)
                }
            };
            self.router = self.router.route(SERVICE_WORKER_PATH, get(handler));
            self
        })
    }
}
