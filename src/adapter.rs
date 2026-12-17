//! Adaptador `axum`: monta a operação, fecha o registry e aplica a política por requisição.
//!
//! O adaptador não concede autorização. Ele valida origem, CSRF, IP e orçamento, chama a
//! porta de autorização e projeta a resposta. Nenhuma camada global decide acesso.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Request, State};
use axum::handler::Handler;
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodFilter, on};
use tokio::sync::Semaphore;

use crate::authority::{
    AuthContext, Authorizer, CsrfConfig, Grant, IpPolicySet, NonceSource, RateKey, RateLimitPolicy,
    RateLimiter, TrustedProxies, client_ip,
};
use crate::contract::{AuthRequirement, Conditional, OperationId, PathParams, RouteSpec};
use crate::error::RouteError;
use crate::policy::{evaluate_conditional, origin_allowed};
use crate::registry::{RouteEntry, RouteRegistry};

/// Restrição de compilação: o primeiro extractor do handler é `R::Params`.
pub trait FirstIs<P> {}

impl<P> FirstIs<P> for (P,) {}
impl<P, R> FirstIs<P> for (P, R) {}
impl<P, R, Q> FirstIs<P> for (P, R, Q) {}
impl<P, R, Q, U> FirstIs<P> for (P, R, Q, U) {}

/// IP derivado da cadeia confiável. Não é identidade.
#[derive(Clone, Copy, Debug)]
pub struct ClientIp(pub Option<IpAddr>);

impl<S> FromRequestParts<S> for ClientIp
where
    S: Send + Sync,
{
    type Rejection = RouteError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> {
        std::future::ready(Ok(parts
            .extensions
            .get::<Self>()
            .copied()
            .unwrap_or(Self(None))))
    }
}

impl<S> FromRequestParts<S> for Grant
where
    S: Send + Sync,
{
    type Rejection = RouteError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> {
        std::future::ready(
            parts
                .extensions
                .get::<Self>()
                .copied()
                .ok_or(RouteError::Unauthenticated),
        )
    }
}

impl IntoResponse for RouteError {
    fn into_response(self) -> Response {
        let retryable = matches!(self, Self::LimitExceeded { .. });
        let status = self.status();
        let envelope = self.envelope();
        let mut response = (status, axum::Json(envelope)).into_response();
        if retryable {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        }
        response
    }
}

/// Aplicação finalizada.
pub struct App<S = ()> {
    router: Router<S>,
    registry: Arc<RouteRegistry>,
}

impl<S> App<S> {
    /// Router `axum`.
    pub fn router(&self) -> Router<S>
    where
        S: Clone,
    {
        self.router.clone()
    }

    /// Registry fechado.
    #[must_use]
    pub fn registry(&self) -> &RouteRegistry {
        &self.registry
    }

    /// Consome em partes.
    pub fn into_parts(self) -> (Router<S>, Arc<RouteRegistry>) {
        (self.router, self.registry)
    }
}

/// Builder de rotas.
pub struct Routes<S = ()> {
    router: Router<S>,
    entries: Vec<RouteEntry>,
    matcher: matchit::Router<()>,
    paths: BTreeSet<&'static str>,
    methods: Vec<(Method, &'static str, OperationId)>,
    errors: Vec<RouteError>,
    authorizer: Option<Arc<dyn Authorizer>>,
    csrf: Option<CsrfConfig>,
    trusted: TrustedProxies,
    ip_policy: IpPolicySet,
    rate_limit: Option<RateLimitPolicy>,
    rate_limiter: Option<Arc<dyn RateLimiter>>,
    nonce: Option<Arc<dyn NonceSource>>,
    canonical_origin: Option<&'static str>,
    mounted: bool,
}

impl<S> Default for Routes<S>
where
    S: Clone + Send + Sync + 'static,
{
    fn default() -> Self {
        Self {
            router: Router::new(),
            entries: Vec::new(),
            matcher: matchit::Router::new(),
            paths: BTreeSet::new(),
            methods: Vec::new(),
            errors: Vec::new(),
            authorizer: None,
            csrf: None,
            trusted: TrustedProxies::default(),
            ip_policy: IpPolicySet::default(),
            rate_limit: None,
            rate_limiter: None,
            nonce: None,
            canonical_origin: None,
            mounted: false,
        }
    }
}

impl Routes<()> {
    /// Começa vazio.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl<S> Routes<S> {
    fn reject_late_config(&mut self) {
        if self.mounted {
            self.errors.push(RouteError::UnsafeManifest {
                reason: "configuração declarada depois do mount",
            });
        }
    }

    /// Declara a porta de autorização.
    #[must_use]
    pub fn with_authorizer(mut self, authorizer: Arc<dyn Authorizer>) -> Self {
        self.reject_late_config();
        self.authorizer = Some(authorizer);
        self
    }

    /// Declara a política de CSRF.
    #[must_use]
    pub fn with_csrf(mut self, csrf: CsrfConfig) -> Self {
        self.reject_late_config();
        self.csrf = Some(csrf);
        self
    }

    /// Declara proxies confiáveis.
    #[must_use]
    pub fn with_trusted_proxies(mut self, trusted: TrustedProxies) -> Self {
        self.reject_late_config();
        self.trusted = trusted;
        self
    }

    /// Declara política de IP.
    #[must_use]
    pub fn with_ip_policy(mut self, policy: IpPolicySet) -> Self {
        self.reject_late_config();
        self.ip_policy = policy;
        self
    }

    /// Declara rate limit e sua porta.
    #[must_use]
    pub fn with_rate_limit(
        mut self,
        policy: RateLimitPolicy,
        limiter: Arc<dyn RateLimiter>,
    ) -> Self {
        self.reject_late_config();
        self.rate_limit = Some(policy);
        self.rate_limiter = Some(limiter);
        self
    }

    /// Declara a fonte de nonce de CSP.
    #[must_use]
    pub fn with_nonce_source(mut self, nonce: Arc<dyn NonceSource>) -> Self {
        self.reject_late_config();
        self.nonce = Some(nonce);
        self
    }

    /// Declara a origem canônica do app. Obrigatória para rotas same-origin não seguras.
    #[must_use]
    pub fn with_canonical_origin(mut self, origin: &'static str) -> Self {
        self.reject_late_config();
        self.canonical_origin = Some(origin);
        self
    }

    /// Monta uma operação. O primeiro extractor precisa ser `R::Params`.
    #[expect(
        clippy::too_many_lines,
        reason = "montagem é uma sequência única de validação e registro"
    )]
    pub fn mount<R, H, T>(mut self, handler: H) -> Self
    where
        R: RouteSpec,
        H: Handler<T, S>,
        T: 'static,
        S: Clone + Send + Sync + 'static,
    {
        self.mounted = true;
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
            *seen_path == path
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
            self.errors.push(RouteError::RouteConflict {
                method,
                path: path.into(),
                with: R::OP,
            });
            return self;
        }
        self.methods.push((method.clone(), path, R::OP));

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

        let semaphore = Arc::new(Semaphore::new(R::BUDGET.max_concurrent));
        let entry_for_handler = Arc::clone(&entry);
        let authorizer = self.authorizer.clone();
        let csrf = self.csrf.clone();
        let trusted = self.trusted.clone();
        let ip_policy = self.ip_policy.clone();
        let rate_limit = self.rate_limit;
        let rate_limiter = self.rate_limiter.clone();
        let nonce_source = self.nonce.clone();
        let canonical_origin = self.canonical_origin;
        let inner = handler.layer(DefaultBodyLimit::max(R::BUDGET.body_bytes));

        let wrapped = move |State(state): State<S>, mut request: Request| {
            let entry = Arc::clone(&entry_for_handler);
            let authorizer = authorizer.clone();
            let csrf = csrf.clone();
            let trusted = trusted.clone();
            let ip_policy = ip_policy.clone();
            let rate_limiter = rate_limiter.clone();
            let nonce_source = nonce_source.clone();
            let inner = inner.clone();
            let semaphore = Arc::clone(&semaphore);
            async move {
                let guard = Guard {
                    entry: &entry,
                    authorizer: authorizer.as_ref(),
                    csrf: csrf.as_ref(),
                    trusted: &trusted,
                    ip_policy: &ip_policy,
                    rate_limiter: rate_limiter.as_ref(),
                    rate_limit,
                    canonical_origin,
                };
                if let Err(response) = guard.check(&mut request) {
                    return response;
                }

                if !entry.policy().handler_cache
                    && let Err(response) = pre_conditional(&entry, &request)
                {
                    return response;
                }

                let is_head =
                    request.method() == Method::HEAD && !entry.policy().handler_cache;
                let nonce = match response_nonce(&entry, nonce_source.as_ref()) {
                    Ok(nonce) => nonce,
                    Err(response) => return response,
                };

                let Ok(permit) = semaphore.try_acquire_owned() else {
                    return RouteError::LimitExceeded {
                        limit: "concurrency",
                    }
                    .into_response();
                };

                let mut response = if is_head {
                    Response::new(axum::body::Body::empty())
                } else {
                    execute(entry.budget().duration, inner.call(request, state)).await
                };

                if let Err(error) = entry.policy().apply(&mut response, nonce.as_deref()) {
                    return error.into_response();
                }
                drop(permit);
                response
            }
        };

        self.router = self.router.route(path, on(filter, wrapped));
        self.entries.push((*entry).clone());
        self
    }

    /// Fecha o registry e aplica os fallbacks canônicos.
    #[expect(
        clippy::too_many_lines,
        reason = "finish valida o manifesto inteiro num único ponto"
    )]
    pub fn finish(self) -> Result<App<S>, RouteError>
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
            if entry.auth() == AuthRequirement::Authenticated && self.authorizer.is_none() {
                return Err(RouteError::UnsafeManifest {
                    reason: "rota autenticada sem autorizador",
                });
            }
            if entry.policy().content_type.starts_with("text/html")
                && !entry.policy().handler_cache
                && self.nonce.is_none()
            {
                return Err(RouteError::UnsafeManifest {
                    reason: "resposta HTML sem fonte de nonce",
                });
            }
            if !entry.policy().cookie.is_none() && self.csrf.is_none() {
                return Err(RouteError::UnsafeManifest {
                    reason: "rota com cookie sem CSRF",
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
        if let Some(origin) = self.canonical_origin {
            let valid = origin.starts_with("https://")
                || origin.starts_with("http://localhost")
                || origin.starts_with("http://127.0.0.1");
            if !valid || origin.ends_with('/') {
                return Err(RouteError::UnsafeManifest {
                    reason: "origem canônica inválida",
                });
            }
        }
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

        let registry = Arc::new(RouteRegistry::build(self.entries)?);
        let operations = registry.valid_operations();

        let mut methods_by_path: BTreeMap<&'static str, Vec<Method>> = BTreeMap::new();
        for (method, path, _) in &self.methods {
            methods_by_path
                .entry(*path)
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

        let router = self
            .router
            .fallback(move |_request: Request| {
                let operations = Arc::clone(&operations);
                async move { RouteError::UnmatchedPath { valid: operations }.into_response() }
            })
            .method_not_allowed_fallback(move |request: Request| {
                let method_matcher = Arc::clone(&method_matcher);
                async move {
                    let path = request.uri().path().to_owned();
                    let allow = method_matcher
                        .at(&path)
                        .map(|matched| {
                            matched
                                .value
                                .iter()
                                .map(Method::as_str)
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_default();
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
                    response
                }
            });

        Ok(App { router, registry })
    }
}

struct Guard<'a> {
    entry: &'a RouteEntry,
    authorizer: Option<&'a Arc<dyn Authorizer>>,
    csrf: Option<&'a CsrfConfig>,
    trusted: &'a TrustedProxies,
    ip_policy: &'a IpPolicySet,
    rate_limiter: Option<&'a Arc<dyn RateLimiter>>,
    rate_limit: Option<RateLimitPolicy>,
    canonical_origin: Option<&'static str>,
}

impl Guard<'_> {
    fn check(&self, request: &mut Request) -> Result<(), Response> {
        let peer = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0);
        let ip = client_ip(peer, request.headers(), self.trusted);
        request.extensions_mut().insert(ClientIp(ip));

        let is_safe = matches!(request.method(), &Method::GET | &Method::HEAD);
        let has_bearer = request.headers().contains_key(header::AUTHORIZATION);
        let early = request
            .headers()
            .get("early-data")
            .is_some_and(|value| value.as_bytes() == b"1");
        if early && (!is_safe || !self.ip_policy.is_unrestricted()) {
            return Err(RouteError::TooEarly.into_response());
        }

        if let Some(ip) = ip
            && !self.ip_policy.allows(ip)
        {
            return Err(RouteError::Forbidden.into_response());
        }
        if ip.is_none() && !self.ip_policy.is_unrestricted() {
            return Err(RouteError::Forbidden.into_response());
        }

        if request.headers().contains_key(header::ORIGIN) {
            if !origin_allowed(
                request.headers(),
                self.entry.origins(),
                self.canonical_origin,
            ) {
                return Err(RouteError::OriginDenied.into_response());
            }
        } else if !is_safe
            && !has_bearer
            && !request
                .headers()
                .contains_key(self.csrf.map_or("x-csrf-token", CsrfConfig::header_name))
        {
            return Err(RouteError::OriginDenied.into_response());
        }

        if request
            .headers()
            .get("sec-fetch-site")
            .is_some_and(|value| value.as_bytes() == b"cross-site")
            && !is_safe
            && !has_bearer
        {
            return Err(RouteError::OriginDenied.into_response());
        }

        let csrf_required = !is_safe
            && (!self.entry.policy().cookie.is_none()
                || (self.entry.auth() == AuthRequirement::Authenticated && !has_bearer));
        if csrf_required {
            match self.csrf {
                Some(csrf) => {
                    if let Err(error) = csrf.validate(request.headers()) {
                        return Err(error.into_response());
                    }
                }
                None => {
                    return Err(RouteError::UnsafeManifest {
                        reason: "rota mutante sem CSRF",
                    }
                    .into_response());
                }
            }
        }

        if let (Some(limiter), Some(policy)) = (self.rate_limiter, self.rate_limit) {
            let key = RateKey {
                operation: self.entry.op(),
                client_ip: ip,
                subject: None,
            };
            if let Err(error) = limiter.check(&key, policy) {
                return Err(error.into_response());
            }
        }

        if self.entry.auth() == AuthRequirement::Authenticated {
            let Some(authorizer) = self.authorizer else {
                return Err(RouteError::Unauthenticated.into_response());
            };
            let context = AuthContext {
                operation: self.entry.op(),
                method: request.method(),
                path: request.uri().path(),
                headers: request.headers(),
                client_ip: ip,
            };
            if let Err(error) = authorizer.authorize(&context) {
                return Err(error.into_response());
            }
            request.extensions_mut().insert(Grant::new());
        }
        Ok(())
    }
}

fn pre_conditional(entry: &RouteEntry, request: &Request) -> Result<(), Response> {
    match evaluate_conditional(request, entry.policy()) {
        Conditional::NotModified => Err(not_modified(entry)),
        Conditional::PreconditionFailed => Err(RouteError::PreconditionFailed.into_response()),
        Conditional::Proceed => Ok(()),
    }
}

fn not_modified(entry: &RouteEntry) -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    if let Err(error) = entry.policy().apply_not_modified(&mut response) {
        return error.into_response();
    }
    response
}

fn response_nonce(
    entry: &RouteEntry,
    nonce_source: Option<&Arc<dyn NonceSource>>,
) -> Result<Option<String>, Response> {
    if entry.policy().handler_cache || !entry.policy().content_type.starts_with("text/html") {
        return Ok(None);
    }
    let Some(source) = nonce_source else {
        return Err(RouteError::UnsafeManifest {
            reason: "HTML sem fonte de nonce",
        }
        .into_response());
    };
    source
        .nonce()
        .map(Some)
        .map_err(IntoResponse::into_response)
}
async fn execute<F>(duration: std::time::Duration, future: F) -> Response
where
    F: Future<Output = Response>,
{
    tokio::time::timeout(duration, future)
        .await
        .unwrap_or_else(|_| RouteError::LimitExceeded { limit: "duration" }.into_response())
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;

    use axum::body::Body;
    use axum::extract::FromRequestParts;
    use axum::http::request::Parts;
    use http::{StatusCode, Uri};
    use serde::Deserialize;
    use tower::ServiceExt as _;

    use super::*;
    use crate::authority::IpPolicy;
    use crate::contract::{
        Budget, CachePlan, CookiePolicy, EffectClass, OriginPolicy, PathParams, RouteSpec,
        sealed::Sealed,
    };

    #[derive(Clone, Debug, Deserialize)]
    struct ItemParams {
        id: String,
    }

    impl<S> FromRequestParts<S> for ItemParams
    where
        S: Send + Sync,
    {
        type Rejection = Infallible;

        fn from_request_parts(
            _parts: &mut Parts,
            _state: &S,
        ) -> impl Future<Output = Result<Self, Self::Rejection>> {
            std::future::ready(Ok(Self { id: "1".to_owned() }))
        }
    }

    impl PathParams for ItemParams {
        const PATH: &'static str = "/items/{id}";

        fn to_uri(&self) -> Uri {
            format!("/items/{}", self.id).parse().expect("uri")
        }
    }

    impl Sealed for ItemParams {}

    impl RouteSpec for ItemParams {
        const OP: OperationId = OperationId::from_static("show_item");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const CACHE: CachePlan = CachePlan::PRIVATE;
        const ORIGINS: OriginPolicy = OriginPolicy::SAME_ORIGIN;
        const BUDGET: Budget = Budget::DEFAULT;
        const VARY: &'static [&'static str] = &[];
        const COOKIE: CookiePolicy = CookiePolicy::NONE;
        const CONTENT_TYPE: &'static str = "application/json";
        const CONTENT_LENGTH: Option<u64> = None;
        type Params = Self;
        type Body = ();
        type Output = http::Response<Body>;
    }

    struct Mutate;

    impl Sealed for Mutate {}

    impl RouteSpec for Mutate {
        const OP: OperationId = OperationId::from_static("mutate_item");
        const METHOD: Method = Method::POST;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::Mutating;
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    async fn show_item(_params: ItemParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .expect("response")
    }

    async fn mutate_item(_params: ItemParams) -> http::Response<Body> {
        show_item(ItemParams { id: "1".to_owned() }).await
    }

    fn app() -> App {
        Routes::new()
            .mount::<ItemParams, _, _>(show_item)
            .finish()
            .expect("app")
    }

    async fn body_text(response: Response) -> String {
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        String::from_utf8(bytes.to_vec()).expect("utf8")
    }

    #[tokio::test]
    async fn matched_operation_returns_ok() {
        let response = app()
            .router()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
    }

    #[tokio::test]
    async fn head_skips_the_handler() {
        let response = app()
            .router()
            .oneshot(
                Request::builder()
                    .method(Method::HEAD)
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, "");
    }

    #[tokio::test]
    async fn unknown_path_lists_options() {
        let response = app()
            .router()
            .oneshot(
                Request::builder()
                    .uri("/missing")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(body_text(response).await.contains("show_item"));
    }

    #[tokio::test]
    async fn method_not_allowed_keeps_allow() {
        let app = Routes::new()
            .with_canonical_origin("https://example.com")
            .mount::<Mutate, _, _>(mutate_item)
            .finish()
            .expect("app");
        let response = app
            .router()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(
            response
                .headers()
                .get(header::ALLOW)
                .and_then(|v| v.to_str().ok()),
            Some("POST")
        );
    }

    #[tokio::test]
    async fn authenticated_route_requires_authorizer_at_boot() {
        struct Secured;

        impl Sealed for Secured {}

        impl RouteSpec for Secured {
            const OP: OperationId = OperationId::from_static("secured");
            const METHOD: Method = Method::GET;
            const AUTH: AuthRequirement = AuthRequirement::Authenticated;
            const EFFECT: EffectClass = EffectClass::ReadOnly;
            type Params = ItemParams;
            type Body = ();
            type Output = http::Response<Body>;
        }

        let result = Routes::new().mount::<Secured, _, _>(show_item).finish();
        assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
    }

    #[test]
    fn ip_policy_type_is_available_to_adapter() {
        let policy = IpPolicySet::parse(IpPolicy::allow(&["10.0.0.0/8"])).expect("policy");
        assert!(policy.allows("10.1.2.3".parse().expect("ip")));
    }
}
