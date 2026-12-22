use super::{
    App, Arc, AuthRequirement, BTreeMap, CanonicalOrigin, HeaderMap, HeaderValue, IntoResponse,
    Method, MethodFilter, MethodProperties, OriginPolicy, Request, RouteError, RouteRegistry,
    Routes, SERVICE_WORKER_PATH, StatusCode, allow_value, apply_response_headers, auy_trace_result,
    canonical_redirect, cors_headers, cors_method_allowed, get, header, is_document, preflight,
    preload_as, serve_revalidated, validate_response_headers, vary_for_policy,
    with_canonical_security,
};

impl<S> Routes<S> {
    /// Fecha o registry e aplica os fallbacks canônicos.
    pub fn finish(self) -> Result<App, RouteError>
    where
        S: Clone + Send + Sync + 'static,
    {
        auy_trace_result!(public, "route", "route.finish", { self.finish_operation() })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "finish valida o manifesto inteiro num único ponto"
    )]
    pub(crate) fn finish_operation(mut self) -> Result<App, RouteError>
    where
        S: Clone + Send + Sync + 'static,
    {
        if let Some(error) = self.errors.into_iter().next() {
            return Err(error);
        }
        if self.entries.is_empty() {
            return Err(RouteError::UnsafeManifest {
                reason: "registry vazio",
            });
        }
        for entry in &self.entries {
            crate::registry::validate_entry(entry)?;
            if entry.effect().requires_confirmation() && self.confirmation.is_none() {
                return Err(RouteError::UnsafeManifest {
                    reason: "efeito consequente exige ledger de confirmação",
                });
            }
            if entry.auth() == AuthRequirement::Authenticated && self.authorizer.is_none() {
                return Err(RouteError::UnsafeManifest {
                    reason: "rota autenticada sem autorizador",
                });
            }
            if entry.auth() == AuthRequirement::Authenticated && self.auth_challenge.is_none() {
                return Err(RouteError::UnsafeManifest {
                    reason: "rota autenticada sem desafio WWW-Authenticate",
                });
            }
            if entry.policy().content_type().starts_with("text/html")
                && !entry.policy().handler_cache()
                && self.nonce.is_none()
            {
                return Err(RouteError::UnsafeManifest {
                    reason: "resposta HTML sem fonte de nonce",
                });
            }
            let session_ride = entry.policy().has_cookies()
                || (entry.auth() == AuthRequirement::Authenticated
                    && !MethodProperties::of(entry.method()).safe);
            if session_ride && !entry.csrf().skips_csrf() && self.csrf.is_none() {
                return Err(RouteError::UnsafeManifest {
                    reason: "rota com sessão sem CSRF",
                });
            }
            if matches!(entry.method(), &Method::TRACE | &Method::CONNECT) {
                return Err(RouteError::PolicyMismatch {
                    op: entry.op(),
                    reason: "método proibido",
                });
            }
        }
        if let Some(csrf) = &self.csrf {
            csrf.validate_config()?;
        }
        if let Some(challenge) = self.auth_challenge
            && HeaderValue::from_str(challenge).is_err()
        {
            return Err(RouteError::UnsafeManifest {
                reason: "desafio de autenticação inválido",
            });
        }
        let parsed_canonical = match self.canonical_origin.as_deref() {
            Some(origin) => Some(CanonicalOrigin::parse(origin).ok_or(
                RouteError::UnsafeManifest {
                    reason: "origem canônica inválida",
                },
            )?),
            None => None,
        };
        if self.canonical_origin.is_none()
            && self.entries.iter().any(|entry| {
                entry.origins().allowed().is_empty()
                    && !matches!(entry.method(), &Method::GET | &Method::HEAD)
            })
        {
            return Err(RouteError::UnsafeManifest {
                reason: "origem canônica ausente",
            });
        }
        let canonical_text = parsed_canonical
            .as_ref()
            .map(|origin| Arc::<str>::from(origin.as_str()));
        if self.canonical_slot.set(canonical_text.clone()).is_err() {
            return Err(RouteError::UnsafeManifest {
                reason: "origem canônica já inicializada",
            });
        }

        let registry = Arc::new(RouteRegistry::build(self.entries)?);
        let operations = registry.valid_operations();
        let security = Arc::new(self.security.to_headers(canonical_text.as_deref()));

        let specials =
            crate::special::compile(self.specials, &registry, canonical_text.as_deref())?;
        let mut router = self.router;
        for (path, asset) in specials {
            if self.matcher.insert(path.path(), ()).is_err() {
                return Err(RouteError::UnsafeManifest {
                    reason: "arquivo especial colide com rota",
                });
            }
            self.paths.insert(path.path());
            self.methods.push((
                Method::GET,
                path.path().to_owned(),
                crate::special::SPECIAL_OPERATION,
            ));
            let asset = Arc::new(asset);
            let special_security = Arc::clone(&security);
            let handler = move |headers: HeaderMap, method: Method| {
                let asset = Arc::clone(&asset);
                let security = Arc::clone(&special_security);
                async move {
                    let response =
                        serve_revalidated(&asset, &method, &headers, crate::special::SPECIAL_CACHE);
                    with_canonical_security(response, Some(&security), None)
                }
            };
            router = router.route(path.path(), get(handler));
        }

        let mut methods_by_path: BTreeMap<&str, Vec<Method>> = BTreeMap::new();
        for (method, path, _) in &self.methods {
            methods_by_path
                .entry(path.as_str())
                .or_default()
                .push(method.clone());
        }
        let mut method_matcher: matchit::Router<Vec<Method>> = matchit::Router::new();
        for (path, methods) in methods_by_path {
            if method_matcher.insert(path, methods).is_err() {
                return Err(RouteError::UnsafeManifest {
                    reason: "conflito de path no finish",
                });
            }
        }
        let method_matcher = Arc::new(method_matcher);

        let mut origins_by_path: BTreeMap<&str, Vec<OriginPolicy>> = BTreeMap::new();
        for entry in registry.entries() {
            origins_by_path
                .entry(entry.path())
                .or_default()
                .push(entry.origins());
        }
        let mut origin_matcher: matchit::Router<Vec<OriginPolicy>> = matchit::Router::new();
        for (path, origins) in origins_by_path {
            if origin_matcher.insert(path, origins).is_err() {
                return Err(RouteError::UnsafeManifest {
                    reason: "conflito de path na política de origem",
                });
            }
        }
        let origins_by_path = Arc::new(origin_matcher);

        let mut preloads: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
        for entry in registry.entries() {
            for path in entry.preload() {
                let static_asset = *path == SERVICE_WORKER_PATH
                    || self.asset_prefixes.iter().any(|prefix| {
                        path.strip_prefix(prefix)
                            .is_some_and(|rest| rest.starts_with('/'))
                    });
                if !static_asset {
                    return Err(RouteError::UnsafeManifest {
                        reason: "preload fora de asset público",
                    });
                }
                preloads
                    .entry(entry.path())
                    .or_default()
                    .push(format!("<{path}>; rel=preload; as={}", preload_as(path)));
            }
        }
        let mut preload_matcher: matchit::Router<HeaderValue> = matchit::Router::new();
        for (path, links) in preloads {
            let Ok(value) = HeaderValue::from_str(&links.join(", ")) else {
                return Err(RouteError::UnsafeManifest {
                    reason: "valor de preload inválido",
                });
            };
            if preload_matcher.insert(path, value).is_err() {
                return Err(RouteError::UnsafeManifest {
                    reason: "conflito de path no preload",
                });
            }
        }
        let preloads = Arc::new(preload_matcher);

        let fallback_security = Arc::clone(&security);
        let cors_origins = Arc::clone(&origins_by_path);
        let preflight_origins = Arc::clone(&origins_by_path);
        let middleware_security = Arc::clone(&security);
        let middleware_methods = Arc::clone(&method_matcher);
        let router = router
            .fallback(move |_request: Request| {
                let operations = Arc::clone(&operations);
                let security = Arc::clone(&fallback_security);
                async move {
                    let response = RouteError::UnmatchedPath { valid: operations }.into_response();
                    with_canonical_security(response, Some(&security), None)
                }
            })
            .method_not_allowed_fallback(move |request: Request| {
                let method_matcher = Arc::clone(&method_matcher);
                let security = Arc::clone(&security);
                let origins = Arc::clone(&preflight_origins);
                async move {
                    if MethodFilter::try_from(request.method().clone()).is_err() {
                        return with_canonical_security(
                            StatusCode::NOT_IMPLEMENTED.into_response(),
                            Some(&security),
                            None,
                        );
                    }
                    let path = request.uri().path().to_owned();
                    let methods = method_matcher
                        .at(&path)
                        .map(|matched| matched.value.clone())
                        .unwrap_or_default();
                    if request.method() == Method::OPTIONS && !methods.is_empty() {
                        let policy = origins
                            .at(&path)
                            .map_or(&[][..], |matched| matched.value.as_slice());
                        return preflight(&request, &methods, policy, &security);
                    }
                    let allow = allow_value(&methods);
                    let allow_value = HeaderValue::from_str(&allow).ok();
                    let error = RouteError::MethodNotAllowed {
                        method: request.method().clone(),
                        path: path.into(),
                        allow,
                    };
                    let mut response = error.into_response();
                    if let Some(value) = allow_value {
                        response.headers_mut().insert(header::ALLOW, value);
                    }
                    with_canonical_security(response, Some(&security), None)
                }
            });

        // Barra final e origem canônica: redireciona antes de casar a rota, para que a
        // variante nunca exista como segunda representação indexável.
        let matcher = Arc::new(self.matcher);
        let canonical = parsed_canonical
            .filter(|_| self.canonical_redirects)
            .map(Arc::new);
        let response_headers = validate_response_headers(&self.response_headers)?;
        let middleware_preloads = preloads;
        let middleware_origins = cors_origins;
        let router = router.layer(axum::middleware::from_fn(
            move |request: Request, next: axum::middleware::Next| {
                let matcher = Arc::clone(&matcher);
                let preloads = Arc::clone(&middleware_preloads);
                let origins = Arc::clone(&middleware_origins);
                let methods = Arc::clone(&middleware_methods);
                let response_headers = Arc::clone(&response_headers);
                let security = Arc::clone(&middleware_security);
                let canonical = canonical.clone();
                async move {
                    let path = request.uri().path();
                    let policy = origins
                        .at(path)
                        .ok()
                        .map(|matched| matched.value.as_slice());
                    let preload = preloads.at(path).ok().map(|matched| matched.value);
                    let methods = methods.at(path).ok().map(|match_| match_.value);
                    let requested_method = request
                        .headers()
                        .get(header::ACCESS_CONTROL_REQUEST_METHOD)
                        .and_then(|value| value.to_str().ok())
                        .map(str::trim);
                    let cors_method_ok =
                        cors_method_allowed(methods.map(Vec::as_slice), requested_method);
                    let is_preflight =
                        request.method() == Method::OPTIONS && requested_method.is_some();
                    let origin = policy
                        .and_then(|_| request.headers().get(header::ORIGIN))
                        .cloned();
                    if let Some(mut response) =
                        canonical_redirect(&request, &matcher, canonical.as_deref())
                    {
                        vary_for_policy(&mut response, policy);
                        let mut response = with_canonical_security(response, Some(&security), None);
                        apply_response_headers(&mut response, &response_headers);
                        return response;
                    }
                    let mut response = next.run(request).await;
                    if let Some(policy) = policy
                        && cors_method_ok
                        && !is_preflight
                    {
                        let origin_text = origin.as_ref().and_then(|value| value.to_str().ok());
                        cors_headers(response.headers_mut(), policy, origin_text);
                    }
                    if response.status().is_success()
                        && is_document(&response)
                        && let Some(value) = preload
                    {
                        response
                            .headers_mut()
                            .entry(header::LINK)
                            .or_insert(value.clone());
                    }
                    apply_response_headers(&mut response, &response_headers);
                    response
                }
            },
        ));

        Ok(App {
            router: router.with_state(self.state),
            registry,
        })
    }
}
