//! Adaptador `axum`: monta a operação, fecha o registry e aplica a política por requisição.
//!
//! O adaptador não concede autorização. Ele valida origem, CSRF, IP e orçamento, chama a
//! porta de autorização e projeta a resposta. Nenhuma camada global decide acesso.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, OriginalUri, Request, State};
use axum::handler::Handler;
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodFilter, get, on};
use http_body::{Body as _, Frame, SizeHint};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::asset::{AssetKey, AssetSource, decode_path};
use crate::authority::{
    AuthContext, Authorizer, ConfirmationLedger, CsrfConfig, EffectDecision, EffectRequest, Grant,
    IpPolicySet, NonceSource, RateKey, RateLimitPolicy, RateLimiter, TrustedProxies, client_ip,
};
use crate::contract::{AuthRequirement, Conditional, ETag, OperationId, PathParams, RouteSpec};
use crate::error::RouteError;
use crate::policy::{SecurityValues, evaluate_conditional, origin_allowed};
use crate::registry::{RouteEntry, RouteRegistry};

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

/// Nonce da CSP desta resposta.
///
/// Inserido nas extensões antes do handler, para que o markup emitido use
/// exatamente o nonce que o header `Content-Security-Policy` declara.
#[derive(Clone, Debug)]
pub struct CspNonce(pub String);

impl CspNonce {
    /// Valor do nonce.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<S> FromRequestParts<S> for CspNonce
where
    S: Send + Sync,
{
    type Rejection = RouteError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> {
        std::future::ready(parts.extensions.get::<Self>().cloned().ok_or(
            RouteError::InvalidRequest {
                reason: "nonce ausente na requisição",
            },
        ))
    }
}

/// Erro do corpo: o limite de eventos é nosso, não do handler.
type BodyError = Box<dyn std::error::Error + Send + Sync>;

/// Um frame do corpo ou o fim do stream.
type FrameResult = Poll<Option<Result<Frame<bytes::Bytes>, BodyError>>>;

/// Corpo que segura o permit do semáforo até o último frame e conta eventos.
///
/// Sem isso o limite de concorrência só vale até o handler devolver o head:
/// um stream lento continuaria sem limite, e `Budget::max_events` não passaria
/// de metadado. O erro do corpo é caixa porque o limite é nosso, não do handler.
struct PermitBody<B> {
    inner: B,
    _permit: OwnedSemaphorePermit,
    frames: u32,
    max_frames: u32,
}

impl<B> PermitBody<B> {
    const fn new(inner: B, permit: OwnedSemaphorePermit, max_frames: u32) -> Self {
        Self {
            inner,
            _permit: permit,
            frames: 0,
            max_frames,
        }
    }
}

impl<B> http_body::Body for PermitBody<B>
where
    B: http_body::Body<Data = bytes::Bytes> + Unpin,
    B::Error: Into<BodyError>,
{
    type Data = bytes::Bytes;
    type Error = BodyError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();
        match Pin::new(&mut this.inner).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => this.count_frame(frame),
            Poll::Ready(Some(Err(error))) => Poll::Ready(Some(Err(error.into()))),
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

impl<B> PermitBody<B> {
    /// Conta o evento e encerra o stream quando o orçamento acaba.
    fn count_frame(&mut self, frame: Frame<bytes::Bytes>) -> FrameResult {
        self.frames = self.frames.saturating_add(1);
        if self.frames > self.max_frames {
            return Poll::Ready(Some(Err(std::io::Error::other(
                "limite de eventos excedido",
            )
            .into())));
        }
        Poll::Ready(Some(Ok(frame)))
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
#[derive(Clone)]
pub struct App<S = ()> {
    router: Router<S>,
    registry: Arc<RouteRegistry>,
}

impl<S> App<S> {
    /// Registry fechado.
    #[must_use]
    pub fn registry(&self) -> &RouteRegistry {
        &self.registry
    }

    /// Única saída pública para o `axum` cru.
    ///
    /// Existe para servir com um listener próprio e para medir o adaptador
    /// contra o `axum` puro (o bench do repositório depende dela). Camadas,
    /// extractors e fallbacks aplicados depois desta chamada não passam pela
    /// política do contrato: nenhuma origem, CSRF, IP, nonce ou cache é
    /// validado por elas. Em produção prefira [`App::serve`] e os métodos
    /// tipados de [`Routes`]; use esta saída só quando essa camada extra for
    /// o objetivo.
    pub fn into_axum(self) -> Router<S> {
        self.router
    }
}

impl App<()> {
    /// Serve o app em um listener já aberto.
    ///
    /// Caminho sancionado para expor a aplicação: nenhuma camada é adicionada
    /// além das que [`Routes`] montou.
    #[cfg(feature = "serve")]
    pub async fn serve(self, listener: tokio::net::TcpListener) -> std::io::Result<()> {
        axum::serve(listener, self.router).await
    }
}

/// Builder de rotas.
pub struct Routes<S = ()> {
    router: Router<S>,
    entries: Vec<RouteEntry>,
    matcher: matchit::Router<()>,
    paths: BTreeSet<&'static str>,
    path_owners: BTreeMap<&'static str, OperationId>,
    security: crate::policy::SecurityHeaders,
    methods: Vec<(Method, &'static str, OperationId)>,
    errors: Vec<RouteError>,
    authorizer: Option<Arc<dyn Authorizer>>,
    csrf: Option<CsrfConfig>,
    trusted: TrustedProxies,
    ip_policy: IpPolicySet,
    rate_limit: Option<RateLimitPolicy>,
    rate_limiter: Option<Arc<dyn RateLimiter>>,
    nonce: Option<Arc<dyn NonceSource>>,
    confirmation: Option<Arc<dyn ConfirmationLedger>>,
    confirmation_header: &'static str,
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
            path_owners: BTreeMap::new(),
            methods: Vec::new(),
            errors: Vec::new(),
            authorizer: None,
            csrf: None,
            trusted: TrustedProxies::default(),
            ip_policy: IpPolicySet::default(),
            rate_limit: None,
            rate_limiter: None,
            nonce: None,
            confirmation: None,
            confirmation_header: "x-confirmation-id",
            canonical_origin: None,
            security: crate::policy::SecurityHeaders::MODERN,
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

    /// Declara o ledger de confirmação de efeitos consequentes.
    #[must_use]
    pub fn with_confirmation(mut self, ledger: Arc<dyn ConfirmationLedger>) -> Self {
        self.reject_late_config();
        self.confirmation = Some(ledger);
        self
    }

    /// Nome do header que carrega o id de confirmação.
    #[must_use]
    pub fn with_confirmation_header(mut self, header: &'static str) -> Self {
        self.reject_late_config();
        self.confirmation_header = header;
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

    /// Declara os headers de segurança aplicados a toda resposta.
    ///
    /// O default é [`SecurityHeaders::MODERN`]; `NONE` desliga os extras.
    #[must_use]
    pub fn with_security_headers(mut self, security: crate::policy::SecurityHeaders) -> Self {
        self.reject_late_config();
        self.security = security;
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
        let confirmation = self.confirmation.clone();
        let confirmation_header = self.confirmation_header;
        let canonical_origin = self.canonical_origin;
        let inner = handler.layer(DefaultBodyLimit::max(R::BUDGET.body_bytes));

        let security = Arc::new(self.security.to_headers(self.canonical_origin));
        let wrapped = move |State(state): State<S>, mut request: Request| {
            let entry = Arc::clone(&entry_for_handler);
            let security = Arc::clone(&security);
            let authorizer = authorizer.clone();
            let csrf = csrf.clone();
            let trusted = trusted.clone();
            let ip_policy = ip_policy.clone();
            let rate_limiter = rate_limiter.clone();
            let nonce_source = nonce_source.clone();
            let confirmation = confirmation.clone();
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
                    confirmation: confirmation.as_ref(),
                    confirmation_header,
                    canonical_origin,
                };
                if let Err(response) = guard.check(&mut request) {
                    return response;
                }

                let validator = entry.policy().validator(request.uri());
                if !entry.policy().handler_cache()
                    && let Err(response) = pre_conditional(&entry, &request, validator.as_ref())
                {
                    return response;
                }

                let nonce = match response_nonce(&entry, nonce_source.as_ref()) {
                    Ok(nonce) => nonce,
                    Err(response) => return response,
                };
                if let Some(nonce) = &nonce {
                    request.extensions_mut().insert(CspNonce(nonce.clone()));
                }

                let is_head = request.method() == Method::HEAD;
                let static_head = is_head && entry.head_static() && !entry.policy().handler_cache();

                let Ok(permit) = semaphore.try_acquire_owned() else {
                    return RouteError::LimitExceeded {
                        limit: "concurrency",
                    }
                    .into_response();
                };

                let mut response = if static_head {
                    drop(permit);
                    Response::new(axum::body::Body::empty())
                } else {
                    let response = match entry.timeout() {
                        Some(duration) => execute(duration, inner.call(request, state)).await,
                        None => inner.call(request, state).await,
                    };
                    bound_response(response, permit, is_head, entry.budget().max_events)
                };

                if let Err(error) =
                    entry
                        .policy()
                        .apply(&mut response, nonce.as_deref(), validator.as_ref())
                {
                    return error.into_response();
                }
                apply_security_headers(
                    &security,
                    entry.policy().content_type().starts_with("text/html"),
                    &mut response,
                );
                response
            }
        };

        self.router = self.router.route(path, on(filter, wrapped));
        self.entries.push((*entry).clone());
        self
    }

    /// Monta uma superfície de assets estáticos sob `prefix`.
    ///
    /// `prefix` começa com `/` e não termina com `/`; a chave é o caminho decodificado
    /// sob ele. A política é fixa: `GET`/`HEAD`, `ETag` do conteúdo, cache imutável,
    /// `Range` de uma faixa, sem cookie e sem autoridade. Assets não entram no registry
    /// de operações porque não têm handler, autoridade nem orçamento.
    ///
    /// Como [`Routes::mount`], chamar `assets` fecha a configuração do app.
    pub fn assets(mut self, prefix: &'static str, source: impl AssetSource) -> Self
    where
        S: Clone + Send + Sync + 'static,
    {
        self.mounted = true;
        if !prefix.starts_with('/')
            || prefix == "/"
            || prefix.ends_with('/')
            || prefix.contains(['{', '}', '*', '%', '\\'])
        {
            self.errors.push(RouteError::InvalidRequest {
                reason: "prefixo de asset inválido",
            });
            return self;
        }
        let pattern = format!("{prefix}/{{*path}}");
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
        let source: Arc<dyn AssetSource> = Arc::new(source);
        let security = Arc::new(self.security.to_headers(self.canonical_origin));
        let handler = move |OriginalUri(uri): OriginalUri, method: Method, headers: HeaderMap| {
            let source = Arc::clone(&source);
            let security = Arc::clone(&security);
            async move {
                let mut response = serve_asset(source.as_ref(), prefix, &uri, &headers, &method);
                let document = response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .is_some_and(|value| value.as_bytes().starts_with(b"text/html"));
                apply_security_headers(&security, document, &mut response);
                response
            }
        };
        self.router = self.router.route(&pattern, get(handler));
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
            if entry.policy().content_type().starts_with("text/html")
                && !entry.policy().handler_cache()
                && self.nonce.is_none()
            {
                return Err(RouteError::UnsafeManifest {
                    reason: "resposta HTML sem fonte de nonce",
                });
            }
            let session_ride = !entry.policy().cookie().is_none()
                || (entry.auth() == AuthRequirement::Authenticated
                    && !matches!(
                        entry.method(),
                        &Method::GET | &Method::HEAD | &Method::OPTIONS
                    ));
            if session_ride && !entry.csrf().is_exempt() && self.csrf.is_none() {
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

        let security = Arc::new(self.security.to_headers(self.canonical_origin));
        let fallback_security = Arc::clone(&security);
        let router = self
            .router
            .fallback(move |_request: Request| {
                let operations = Arc::clone(&operations);
                let security = Arc::clone(&fallback_security);
                async move {
                    let mut response =
                        RouteError::UnmatchedPath { valid: operations }.into_response();
                    apply_security_headers(&security, false, &mut response);
                    response
                }
            })
            .method_not_allowed_fallback(move |request: Request| {
                let method_matcher = Arc::clone(&method_matcher);
                let security = Arc::clone(&security);
                async move {
                    let path = request.uri().path().to_owned();
                    let allow = method_matcher
                        .at(&path)
                        .map(|matched| allow_value(matched.value.as_slice()))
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
                    apply_security_headers(&security, false, &mut response);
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
    confirmation: Option<&'a Arc<dyn ConfirmationLedger>>,
    confirmation_header: &'static str,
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
        // Bearer de verdade: esquema nomeado e token não vazio. Presença crua de
        // `Authorization` não pode pular as checagens de origem/CSRF.
        let has_bearer = request
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .is_some_and(|(scheme, token)| {
                scheme.eq_ignore_ascii_case("bearer") && !token.trim().is_empty()
            });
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

        self.origin_gate(
            request,
            Caller {
                is_safe,
                has_bearer,
            },
        )?;

        let csrf_required = !is_safe
            && !self.entry.csrf().is_exempt()
            && (!self.entry.policy().cookie().is_none()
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

        self.confirm_effect(request, ip)
    }

    /// Pede decisão ao ledger antes de qualquer efeito consequente.
    fn confirm_effect(&self, request: &Request, ip: Option<IpAddr>) -> Result<(), Response> {
        if !self.entry.effect().requires_confirmation() {
            return Ok(());
        }
        let Some(ledger) = self.confirmation else {
            return Err(RouteError::UnsafeManifest {
                reason: "efeito consequente sem ledger",
            }
            .into_response());
        };
        let effect = EffectRequest {
            operation: self.entry.op(),
            method: request.method(),
            path: request.uri().path(),
            client_ip: ip,
            confirmation: request
                .headers()
                .get(self.confirmation_header)
                .and_then(|value| value.to_str().ok()),
        };
        match ledger.decide(&effect) {
            Ok(EffectDecision::Confirmed) => Ok(()),
            Ok(EffectDecision::Pending { id, diff }) => Err(RouteError::ConfirmationRequired {
                id: id.into(),
                diff: diff.into(),
            }
            .into_response()),
            Ok(EffectDecision::Denied) => Err(RouteError::Forbidden.into_response()),
            Err(error) => Err(error.into_response()),
        }
    }

    /// Origem declarada, `Sec-Fetch-Site` e presença de CSRF antes do efeito.
    fn origin_gate(&self, request: &Request, caller: Caller) -> Result<(), Response> {
        let Caller {
            is_safe,
            has_bearer,
        } = caller;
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

        // `Sec-Fetch-Site: cross-site` só nega quando a política da operação é
        // same-origin; uma origem declarada na allowlist é justamente o caso
        // legítimo de chamada cross-origin.
        if self.entry.origins().allowed().is_empty()
            && request
                .headers()
                .get("sec-fetch-site")
                .is_some_and(|value| value.as_bytes() == b"cross-site")
            && !is_safe
            && !has_bearer
        {
            return Err(RouteError::OriginDenied.into_response());
        }
        Ok(())
    }
}

/// O que já se sabe da requisição antes das checagens de origem.
#[derive(Clone, Copy, Debug)]
struct Caller {
    is_safe: bool,
    has_bearer: bool,
}

/// Insere os headers de segurança sem sobrescrever o que o handler já definiu.
fn apply_security_headers(values: &SecurityValues, document: bool, response: &mut Response) {
    let target = response.headers_mut();
    for (name, value) in values.always() {
        target.entry(name.clone()).or_insert_with(|| value.clone());
    }
    if document {
        for (name, value) in values.documents() {
            target.entry(name.clone()).or_insert_with(|| value.clone());
        }
    }
}

/// Valor de `Allow` na ordem canônica, com `HEAD` junto de `GET`.
fn allow_value(methods: &[Method]) -> String {
    let mut names: Vec<&str> = Vec::with_capacity(methods.len().saturating_add(1));
    for method in methods {
        names.push(method.as_str());
        if *method == Method::GET {
            names.push("HEAD");
        }
    }
    names.sort_unstable();
    names.dedup();
    names.join(", ")
}

fn pre_conditional(
    entry: &RouteEntry,
    request: &Request,
    validator: Option<&ETag>,
) -> Result<(), Response> {
    match evaluate_conditional(request, entry.policy(), validator) {
        Conditional::NotModified => Err(not_modified(entry, validator)),
        Conditional::PreconditionFailed => Err(RouteError::PreconditionFailed.into_response()),
        Conditional::Proceed => Ok(()),
    }
}

fn not_modified(entry: &RouteEntry, validator: Option<&ETag>) -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    if let Err(error) = entry.policy().apply_not_modified(&mut response, validator) {
        return error.into_response();
    }
    response
}

fn response_nonce(
    entry: &RouteEntry,
    nonce_source: Option<&Arc<dyn NonceSource>>,
) -> Result<Option<String>, Response> {
    if entry.policy().handler_cache() || !entry.policy().content_type().starts_with("text/html") {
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
/// Segura o permit até o último frame e aplica o orçamento de eventos.
fn bound_response(
    response: Response,
    permit: OwnedSemaphorePermit,
    is_head: bool,
    max_events: u32,
) -> Response {
    let (mut parts, body) = response.into_parts();
    if is_head {
        drop(permit);
        parts.headers.remove(header::TRANSFER_ENCODING);
        return Response::from_parts(parts, axum::body::Body::empty());
    }
    if body.is_end_stream() {
        drop(permit);
        return Response::from_parts(parts, body);
    }
    let body = axum::body::Body::new(PermitBody::new(body, permit, max_events));
    Response::from_parts(parts, body)
}

async fn execute<F>(duration: std::time::Duration, future: F) -> Response
where
    F: Future<Output = Response>,
{
    tokio::time::timeout(duration, future)
        .await
        .unwrap_or_else(|_| RouteError::LimitExceeded { limit: "duration" }.into_response())
}

/// Política fixa de asset: conteúdo identificado pelo hash é imutável.
const ASSET_CACHE: HeaderValue = HeaderValue::from_static("public, max-age=31536000, immutable");

/// Faixa de bytes pedida.
enum ByteRange {
    /// Sem `Range` (ou faixa ignorada): resposta completa.
    None,
    /// Faixa fechada inclusiva.
    Single(u64, u64),
    /// Início além do conteúdo.
    Unsatisfiable,
}

/// Serve um asset do manifesto: `ETag` do hash, `Range` de uma faixa, `HEAD` sem corpo.
fn serve_asset(
    source: &dyn AssetSource,
    prefix: &str,
    uri: &Uri,
    headers: &HeaderMap,
    method: &Method,
) -> Response {
    let Some(raw) = uri
        .path()
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return asset_not_found();
    };
    let Some(decoded) = decode_path(raw) else {
        return asset_not_found();
    };
    let Some(key) = AssetKey::try_new(&decoded) else {
        return asset_not_found();
    };
    let Some(asset) = source.get(&key) else {
        return asset_not_found();
    };
    let length = u64::try_from(asset.len()).unwrap_or(u64::MAX);

    if let Some(value) = headers.get(header::IF_MATCH)
        && !etag_matches(value, asset.etag(), true)
    {
        let mut response = Response::new(axum::body::Body::empty());
        *response.status_mut() = StatusCode::PRECONDITION_FAILED;
        return response;
    }
    if let Some(value) = headers.get(header::IF_NONE_MATCH)
        && etag_matches(value, asset.etag(), false)
    {
        let mut response = Response::new(axum::body::Body::empty());
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        let out = response.headers_mut();
        out.insert(header::ETAG, asset.etag_header().clone());
        out.insert(header::CACHE_CONTROL, ASSET_CACHE);
        return response;
    }

    let range = headers
        .get(header::RANGE)
        .filter(|_| if_range_ok(headers, asset.etag()))
        .map_or(ByteRange::None, |value| parse_byte_range(value, length));

    let (mut response, content_length) = match range {
        ByteRange::Unsatisfiable => {
            let mut response = Response::new(axum::body::Body::empty());
            *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
            let out = response.headers_mut();
            if let Ok(value) = HeaderValue::from_str(&format!("bytes */{length}")) {
                out.insert(header::CONTENT_RANGE, value);
            }
            out.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            return response;
        }
        ByteRange::Single(start, end) => {
            let body = asset.slice(start, end);
            let mut response = Response::new(axum::body::Body::from(body));
            *response.status_mut() = StatusCode::PARTIAL_CONTENT;
            if let Ok(value) = HeaderValue::from_str(&format!("bytes {start}-{end}/{length}")) {
                response.headers_mut().insert(header::CONTENT_RANGE, value);
            }
            (response, Some(end.saturating_sub(start).saturating_add(1)))
        }
        ByteRange::None => (
            Response::new(axum::body::Body::from(asset.bytes().clone())),
            None,
        ),
    };

    if method == Method::HEAD {
        *response.body_mut() = axum::body::Body::empty();
    }
    let out = response.headers_mut();
    out.insert(header::ETAG, asset.etag_header().clone());
    out.insert(header::CACHE_CONTROL, ASSET_CACHE);
    out.insert(header::CONTENT_TYPE, asset.content_type().clone());
    out.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    out.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(last_modified) = asset.last_modified() {
        out.insert(header::LAST_MODIFIED, last_modified.clone());
    }
    match content_length {
        Some(content_length) => {
            if let Ok(value) = HeaderValue::from_str(&content_length.to_string()) {
                out.insert(header::CONTENT_LENGTH, value);
            }
        }
        None => {
            out.insert(header::CONTENT_LENGTH, asset.length_header().clone());
        }
    }
    response
}

fn asset_not_found() -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

/// Compara `If-Match` (forte) ou `If-None-Match` (fraca) com o `ETag` do asset.
fn etag_matches(value: &HeaderValue, etag: &ETag, strong_only: bool) -> bool {
    let Ok(text) = value.to_str() else {
        return false;
    };
    if text.trim() == "*" {
        return true;
    }
    text.split(',').any(|candidate| {
        let candidate = candidate.trim();
        let (weak, tag) = candidate
            .strip_prefix("W/")
            .map_or((false, candidate), |rest| (true, rest));
        if strong_only && weak {
            return false;
        }
        tag.strip_prefix('"').and_then(|tag| tag.strip_suffix('"')) == Some(etag.opaque())
    })
}

/// `If-Range` só aceita a faixa quando representa o mesmo `ETag`.
fn if_range_ok(headers: &HeaderMap, etag: &ETag) -> bool {
    headers.get(header::IF_RANGE).is_none_or(|value| {
        value
            .to_str()
            .is_ok_and(|text| text.trim().trim_matches('"') == etag.opaque())
    })
}

/// Analisa uma única faixa `bytes=`. Multi-faixa é ignorada (resposta completa).
fn parse_byte_range(value: &HeaderValue, length: u64) -> ByteRange {
    let Ok(text) = value.to_str() else {
        return ByteRange::None;
    };
    let Some(spec) = text.strip_prefix("bytes=") else {
        return ByteRange::None;
    };
    if spec.contains(',') {
        return ByteRange::None;
    }
    let Some((start, end)) = spec.split_once('-') else {
        return ByteRange::None;
    };
    let (start, end) = (start.trim(), end.trim());
    if start.is_empty() {
        let Ok(suffix) = end.parse::<u64>() else {
            return ByteRange::None;
        };
        if suffix == 0 || length == 0 {
            return ByteRange::Unsatisfiable;
        }
        return ByteRange::Single(length.saturating_sub(suffix), length.saturating_sub(1));
    }
    let Ok(start) = start.parse::<u64>() else {
        return ByteRange::None;
    };
    if start >= length {
        return ByteRange::Unsatisfiable;
    }
    let last = length.saturating_sub(1);
    let end = if end.is_empty() {
        last
    } else {
        match end.parse::<u64>() {
            Ok(end) => end.min(last),
            Err(_) => return ByteRange::None,
        }
    };
    if end < start {
        // RFC 9110: faixa inválida é ignorada, não é 416.
        return ByteRange::None;
    }
    ByteRange::Single(start, end)
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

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
            .clone()
            .into_axum()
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
    async fn head_runs_the_handler_and_drops_the_body() {
        let response = app()
            .clone()
            .into_axum()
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
            .clone()
            .into_axum()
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
            .clone()
            .into_axum()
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

    #[derive(Clone, Debug, Deserialize)]
    struct PublicParams;

    impl<S> FromRequestParts<S> for PublicParams
    where
        S: Send + Sync,
    {
        type Rejection = Infallible;

        fn from_request_parts(
            _parts: &mut Parts,
            _state: &S,
        ) -> impl Future<Output = Result<Self, Self::Rejection>> {
            std::future::ready(Ok(Self))
        }
    }

    impl PathParams for PublicParams {
        const PATH: &'static str = "/items/{id}";

        fn to_uri(&self) -> Uri {
            Uri::from_static("/items/1")
        }
    }

    impl Sealed for PublicParams {}

    impl RouteSpec for PublicParams {
        const OP: OperationId = OperationId::from_static("show_public");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const CACHE: CachePlan = CachePlan::public(std::time::Duration::from_secs(60), "v1");
        type Params = Self;
        type Body = ();
        type Output = http::Response<Body>;
    }

    async fn public_item(_params: PublicParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .body(Body::from("ok"))
            .expect("response")
    }

    #[tokio::test]
    async fn head_matches_get_status_and_drops_body() {
        async fn missing(_params: ItemParams) -> http::Response<Body> {
            http::Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Body::from("nope"))
                .expect("response")
        }
        let app = Routes::new()
            .mount::<ItemParams, _, _>(missing)
            .finish()
            .expect("app");
        let get = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let head = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .method(Method::HEAD)
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(get.status(), StatusCode::NOT_FOUND);
        assert_eq!(head.status(), get.status());
        assert_eq!(body_text(head).await, "");
    }

    #[tokio::test]
    async fn set_cookie_without_policy_is_rejected() {
        async fn with_cookie(_params: ItemParams) -> http::Response<Body> {
            http::Response::builder()
                .status(StatusCode::OK)
                .header(header::SET_COOKIE, "evil=1; Domain=example.com; Path=/")
                .body(Body::empty())
                .expect("response")
        }
        let app = Routes::new()
            .mount::<ItemParams, _, _>(with_cookie)
            .finish()
            .expect("app");
        let response = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn etag_is_per_url_and_304_keeps_baseline_headers() {
        let app = Routes::new()
            .mount::<PublicParams, _, _>(public_item)
            .finish()
            .expect("app");
        let first = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let second = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/items/2")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let first_etag = first.headers().get(header::ETAG).cloned().expect("etag");
        let second_etag = second.headers().get(header::ETAG).cloned().expect("etag");
        assert_ne!(first_etag, second_etag);

        let not_modified = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .header(header::IF_NONE_MATCH, first_etag)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(not_modified.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(
            not_modified
                .headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|value| value.to_str().ok()),
            Some("nosniff")
        );
        assert!(not_modified.headers().contains_key(header::ETAG));
    }

    #[tokio::test]
    async fn not_modified_skips_the_handler() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let handler = move |_params: PublicParams| {
            let counter = Arc::clone(&counter);
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                http::Response::builder()
                    .status(StatusCode::OK)
                    .body(Body::from("ok"))
                    .expect("response")
            }
        };
        let app = Routes::new()
            .mount::<PublicParams, _, _>(handler)
            .finish()
            .expect("app");
        let first = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let etag = first.headers().get(header::ETAG).cloned().expect("etag");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let second = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .header(header::IF_NONE_MATCH, etag)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(second.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[derive(Clone, Debug, Deserialize)]
    struct StreamingParams;

    impl<S> FromRequestParts<S> for StreamingParams
    where
        S: Send + Sync,
    {
        type Rejection = Infallible;

        fn from_request_parts(
            _parts: &mut Parts,
            _state: &S,
        ) -> impl Future<Output = Result<Self, Self::Rejection>> {
            std::future::ready(Ok(Self))
        }
    }

    impl PathParams for StreamingParams {
        const PATH: &'static str = "/stream";

        fn to_uri(&self) -> Uri {
            Uri::from_static("/stream")
        }
    }

    impl Sealed for StreamingParams {}

    impl RouteSpec for StreamingParams {
        const OP: OperationId = OperationId::from_static("stream_items");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const BUDGET: Budget = Budget {
            body_bytes: 1_024,
            max_events: 0,
            max_concurrent: 4,
        };
        type Params = Self;
        type Body = ();
        type Output = http::Response<Body>;
    }

    async fn stream_one(_params: StreamingParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .body(Body::from("x"))
            .expect("response")
    }

    #[tokio::test]
    async fn event_budget_ends_the_body() {
        let app = Routes::new()
            .mount::<StreamingParams, _, _>(stream_one)
            .finish()
            .expect("app");
        let response = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/stream")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let error = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect_err("limite");
        assert!(error.to_string().contains("limite"));
    }

    #[tokio::test]
    async fn conflicting_route_names_the_owner() {
        #[derive(Clone, Debug, Deserialize)]
        struct OtherParams;

        impl<S> FromRequestParts<S> for OtherParams
        where
            S: Send + Sync,
        {
            type Rejection = Infallible;

            fn from_request_parts(
                _parts: &mut Parts,
                _state: &S,
            ) -> impl Future<Output = Result<Self, Self::Rejection>> {
                std::future::ready(Ok(Self))
            }
        }

        impl PathParams for OtherParams {
            const PATH: &'static str = "/items/{name}";

            fn to_uri(&self) -> Uri {
                Uri::from_static("/items/1")
            }
        }

        impl Sealed for OtherParams {}

        impl RouteSpec for OtherParams {
            const OP: OperationId = OperationId::from_static("other_item");
            const METHOD: Method = Method::GET;
            const AUTH: AuthRequirement = AuthRequirement::Public;
            const EFFECT: EffectClass = EffectClass::ReadOnly;
            type Params = Self;
            type Body = ();
            type Output = http::Response<Body>;
        }

        async fn other_item(_params: OtherParams) -> http::Response<Body> {
            http::Response::builder()
                .status(StatusCode::OK)
                .body(Body::empty())
                .expect("response")
        }

        let result = Routes::new()
            .mount::<ItemParams, _, _>(show_item)
            .mount::<OtherParams, _, _>(other_item)
            .finish();
        let error = result.err().expect("conflito");
        assert!(matches!(
            error,
            RouteError::RouteConflict { with, .. }
                if with == OperationId::from_static("show_item")
        ));
    }

    use crate::authority::{ConfirmationLedger, EffectDecision, EffectRequest};

    struct TestLedger(EffectDecision);

    impl ConfirmationLedger for TestLedger {
        fn decide(&self, request: &EffectRequest<'_>) -> Result<EffectDecision, RouteError> {
            assert_eq!(request.operation, OperationId::from_static("consequential"));
            Ok(self.0.clone())
        }
    }

    struct Consequential;

    impl Sealed for Consequential {}

    impl RouteSpec for Consequential {
        const OP: OperationId = OperationId::from_static("consequential");
        const METHOD: Method = Method::POST;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::Consequential;
        const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://example.com"]);
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    async fn run_effect(decision: EffectDecision) -> (StatusCode, usize) {
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&calls);
        let handler = move |_params: ItemParams| {
            let counter = Arc::clone(&counter);
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                http::Response::builder()
                    .status(StatusCode::OK)
                    .body(Body::empty())
                    .expect("response")
            }
        };
        let app = Routes::new()
            .with_confirmation(Arc::new(TestLedger(decision)))
            .mount::<Consequential, _, _>(handler)
            .finish()
            .expect("app");
        let response = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/items/1")
                    .header(header::ORIGIN, "https://example.com")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        (response.status(), calls.load(Ordering::SeqCst))
    }

    #[tokio::test]
    async fn consequential_without_ledger_is_rejected_at_boot() {
        let result = Routes::new()
            .mount::<Consequential, _, _>(show_item)
            .finish();
        assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
    }

    #[tokio::test]
    async fn confirmed_effect_reaches_the_handler() {
        assert_eq!(
            run_effect(EffectDecision::Confirmed).await,
            (StatusCode::OK, 1)
        );
    }

    #[tokio::test]
    async fn pending_effect_stops_before_the_handler() {
        let (status, calls) = run_effect(EffectDecision::Pending {
            id: "confirm-1".to_owned(),
            diff: "- a\n+ b".to_owned(),
        })
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(calls, 0);
    }

    #[tokio::test]
    async fn denied_effect_is_forbidden() {
        assert_eq!(
            run_effect(EffectDecision::Denied).await,
            (StatusCode::FORBIDDEN, 0)
        );
    }

    fn asset_manifest() -> BTreeMap<&'static str, crate::asset::Asset> {
        let mut manifest = BTreeMap::new();
        manifest.insert(
            "css/app.css",
            crate::asset::Asset::new("body{}", "text/css", None).expect("asset"),
        );
        manifest
    }

    fn asset_app() -> Routes {
        Routes::new()
            .mount::<StreamingParams, _, _>(stream_one)
            .assets("/assets", asset_manifest())
    }

    #[tokio::test]
    async fn asset_is_served_with_content_identity() {
        let app = asset_app().finish().expect("app");
        let response = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri("/assets/css/app.css")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        let headers = response.headers();
        assert!(headers.get(header::ETAG).is_some());
        assert_eq!(
            headers
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("public, max-age=31536000, immutable")
        );
        assert_eq!(
            headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("text/css")
        );
        assert_eq!(
            headers
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()),
            Some("6")
        );
    }

    #[tokio::test]
    async fn asset_conditional_range_and_head() {
        let app = asset_app().finish().expect("app");
        let router = app.clone().into_axum();
        let first = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/css/app.css")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        let etag = first.headers().get(header::ETAG).expect("etag").clone();

        let not_modified = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/css/app.css")
                    .header(header::IF_NONE_MATCH, etag)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(not_modified.status(), StatusCode::NOT_MODIFIED);

        let partial = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/css/app.css")
                    .header(header::RANGE, "bytes=0-1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            partial
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok()),
            Some("bytes 0-1/6")
        );

        let unsatisfiable = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/css/app.css")
                    .header(header::RANGE, "bytes=99-")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(unsatisfiable.status(), StatusCode::RANGE_NOT_SATISFIABLE);

        let invalid = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/css/app.css")
                    .header(header::RANGE, "bytes=3-2")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(invalid.status(), StatusCode::OK);

        let head = router
            .oneshot(
                Request::builder()
                    .method(Method::HEAD)
                    .uri("/assets/css/app.css")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(head.status(), StatusCode::OK);
        assert_eq!(
            head.headers()
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()),
            Some("6")
        );
    }

    #[tokio::test]
    async fn asset_unknown_and_traversal_are_404() {
        let app = asset_app().finish().expect("app");
        let router = app.clone().into_axum();
        for uri in [
            "/assets/missing.css",
            "/assets/..%2Fsecret",
            "/assets/css%2F..%2F..%2Fsecret",
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .body(Body::empty())
                        .expect("request"),
                )
                .await
                .expect("response");
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        }
    }

    #[test]
    fn ip_policy_type_is_available_to_adapter() {
        let policy = IpPolicySet::parse(IpPolicy::allow(&["10.0.0.0/8"])).expect("policy");
        assert!(policy.allows("10.1.2.3".parse().expect("ip")));
    }

    struct AllowAll;

    impl Authorizer for AllowAll {
        fn authorize(&self, _context: &AuthContext<'_>) -> Result<(), RouteError> {
            Ok(())
        }
    }

    const CSRF_SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

    struct SecureMutate;

    impl Sealed for SecureMutate {}

    impl RouteSpec for SecureMutate {
        const OP: OperationId = OperationId::from_static("secure_mutate");
        const METHOD: Method = Method::POST;
        const AUTH: AuthRequirement = AuthRequirement::Authenticated;
        const EFFECT: EffectClass = EffectClass::Mutating;
        const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]);
        const CSRF: crate::contract::CsrfRoute =
            crate::contract::CsrfRoute::Exempt("webhook assinado");
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    struct StrictMutate;

    impl Sealed for StrictMutate {}

    impl RouteSpec for StrictMutate {
        const OP: OperationId = OperationId::from_static("strict_mutate");
        const METHOD: Method = Method::POST;
        const AUTH: AuthRequirement = AuthRequirement::Authenticated;
        const EFFECT: EffectClass = EffectClass::Mutating;
        const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]);
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    fn mutate_request() -> Request {
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://api.example")
            .header(header::COOKIE, "__Host-session=session-1")
            .body(Body::empty())
            .expect("request")
    }

    #[tokio::test]
    async fn csrf_exemption_skips_validation_with_declared_origin() {
        let app = Routes::new()
            .with_authorizer(Arc::new(AllowAll))
            .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
            .with_canonical_origin("https://api.example")
            .mount::<SecureMutate, _, _>(mutate_item)
            .finish()
            .expect("app");
        let response = app
            .clone()
            .into_axum()
            .oneshot(mutate_request())
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn unexempted_mutation_without_token_is_rejected() {
        let app = Routes::new()
            .with_authorizer(Arc::new(AllowAll))
            .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
            .with_canonical_origin("https://api.example")
            .mount::<StrictMutate, _, _>(mutate_item)
            .finish()
            .expect("app");
        let response = app
            .clone()
            .into_axum()
            .oneshot(mutate_request())
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn authenticated_mutation_requires_csrf_at_boot() {
        let result = Routes::new()
            .with_authorizer(Arc::new(AllowAll))
            .mount::<StrictMutate, _, _>(mutate_item)
            .finish();
        assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
    }

    #[tokio::test]
    async fn security_headers_cover_route_and_fallback() {
        let app = Routes::new()
            .with_canonical_origin("https://example.com")
            .mount::<ItemParams, _, _>(show_item)
            .finish()
            .expect("app");
        let router = app.into_axum();
        let matched = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/items/1")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(
            matched
                .headers()
                .get(header::STRICT_TRANSPORT_SECURITY)
                .and_then(|value| value.to_str().ok()),
            Some("max-age=63072000")
        );
        assert!(
            matched
                .headers()
                .contains_key("cross-origin-resource-policy")
        );
        // COOP é header de documento: não sai em resposta JSON.
        assert!(!matched.headers().contains_key("cross-origin-opener-policy"));
        let missing = router
            .oneshot(
                Request::builder()
                    .uri("/missing")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert!(
            missing
                .headers()
                .contains_key("cross-origin-resource-policy")
        );
        assert_eq!(
            missing
                .headers()
                .get(header::STRICT_TRANSPORT_SECURITY)
                .and_then(|value| value.to_str().ok()),
            Some("max-age=63072000")
        );
    }
}
