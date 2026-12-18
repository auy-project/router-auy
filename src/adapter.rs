//! Adaptador `axum`: monta a operação, fecha o registry e aplica a política por requisição.
//!
//! O adaptador não concede autorização. Ele valida origem, CSRF, IP e orçamento, chama a
//! porta de autorização e projeta a resposta. Nenhuma camada global decide acesso.

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use tower::Service;

use axum::Router;
use axum::extract::{
    ConnectInfo, DefaultBodyLimit, Form, FromRequest, FromRequestParts, Json, OriginalUri, Query,
    Request, State,
};
use axum::handler::Handler;
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header, uri::Authority};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodFilter, get, on};
use http_body::{Body as _, Frame, SizeHint};
use serde::de::DeserializeOwned;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::asset::{AssetKey, AssetSource, decode_path};
use crate::authority::{
    AuthContext, Authorizer, ConfirmationLedger, CsrfConfig, EffectDecision, EffectRequest, Grant,
    IpPolicySet, NonceSource, RateKey, RateLimitPolicy, RateLimiter, TrustedProxies, client_ip,
};
use crate::contract::{
    AuthRequirement, Conditional, ETag, MethodProperties, OperationId, OriginPolicy, PathParams,
    RouteSpec,
};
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

/// Resultado de um handler com o erro do contrato.
pub type RouteResult<T = Response> = Result<T, RouteError>;

/// Contexto tipado de uma operação.
///
/// Reúne os parâmetros já validados, os metadados da requisição e o corpo ainda
/// não consumido. É um extractor: deve ser o último argumento do handler.
pub struct Ctx<R>
where
    R: RouteSpec,
{
    params: R::Params,
    parts: Parts,
    body: axum::body::Body,
}

impl<R> Ctx<R>
where
    R: RouteSpec,
{
    /// Parâmetros de path já extraídos.
    #[must_use]
    pub fn params(&self) -> &R::Params {
        &self.params
    }

    /// Headers da requisição.
    #[must_use]
    pub fn headers(&self) -> &HeaderMap {
        &self.parts.headers
    }

    /// Método da requisição.
    #[must_use]
    pub fn method(&self) -> &Method {
        &self.parts.method
    }

    /// URI da requisição.
    #[must_use]
    pub fn uri(&self) -> &Uri {
        &self.parts.uri
    }

    /// Valor de um cookie do request, sem decodificação.
    #[must_use]
    pub fn cookie(&self, name: &str) -> Option<&str> {
        crate::policy::cookie_value(&self.parts.headers, name)
    }

    /// Query string tipada.
    pub async fn query<T>(&mut self) -> Result<T, RouteError>
    where
        T: DeserializeOwned,
    {
        let Query(query) = Query::<T>::from_request_parts(&mut self.parts, &())
            .await
            .map_err(|_| RouteError::InvalidRequest {
                reason: "query inválida",
            })?;
        Ok(query)
    }

    /// Corpo JSON tipado.
    pub async fn json<T>(self) -> Result<T, RouteError>
    where
        T: DeserializeOwned,
    {
        let request = Request::from_parts(self.parts, self.body);
        let Json(value) = Json::<T>::from_request(request, &()).await.map_err(|_| {
            RouteError::InvalidRequest {
                reason: "json inválido",
            }
        })?;
        Ok(value)
    }

    /// Corpo de formulário tipado.
    pub async fn form<T>(self) -> Result<T, RouteError>
    where
        T: DeserializeOwned,
    {
        let request = Request::from_parts(self.parts, self.body);
        let Form(value) = Form::<T>::from_request(request, &()).await.map_err(|_| {
            RouteError::InvalidRequest {
                reason: "formulário inválido",
            }
        })?;
        Ok(value)
    }

    /// Corpo cru.
    pub async fn bytes(self) -> Result<bytes::Bytes, RouteError> {
        let request = Request::from_parts(self.parts, self.body);
        axum::body::Bytes::from_request(request, &())
            .await
            .map_err(|_| RouteError::InvalidRequest {
                reason: "corpo inválido",
            })
    }

    /// Nonce da CSP desta resposta.
    pub async fn nonce(&mut self) -> Result<String, RouteError> {
        let CspNonce(nonce) = CspNonce::from_request_parts(&mut self.parts, &()).await?;
        Ok(nonce)
    }

    /// IP derivado da cadeia confiável.
    pub async fn client_ip(&mut self) -> Result<Option<IpAddr>, RouteError> {
        let ClientIp(ip) = ClientIp::from_request_parts(&mut self.parts, &()).await?;
        Ok(ip)
    }
}

impl<S, R> FromRequest<S> for Ctx<R>
where
    S: Send + Sync,
    R: RouteSpec,
    R::Params: FromRequestParts<S>,
    <R::Params as FromRequestParts<S>>::Rejection: Into<RouteError>,
{
    type Rejection = RouteError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (mut parts, body) = request.into_parts();
        let params = R::Params::from_request_parts(&mut parts, state)
            .await
            .map_err(Into::into)?;
        Ok(Self {
            params,
            parts,
            body,
        })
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
        let retry_after = match &self {
            Self::LimitExceeded { retry_after, .. } => *retry_after,
            _ => None,
        };
        let status = self.status();
        let envelope = self.envelope();
        let mut response = (status, Json(envelope)).into_response();
        if let Some(retry_after) = retry_after
            && let Ok(value) = HeaderValue::from_str(&retry_after.as_secs().max(1).to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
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

impl Service<Request> for App<()> {
    type Response = Response;
    type Error = Infallible;
    type Future = <Router<()> as Service<Request>>::Future;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        <Router<()> as Service<Request>>::poll_ready(&mut self.router, cx)
    }

    fn call(&mut self, request: Request) -> Self::Future {
        <Router<()> as Service<Request>>::call(&mut self.router, request)
    }
}

impl App<()> {
    /// Serve o app em um listener já aberto.
    ///
    /// Caminho sancionado para expor a aplicação: nenhuma camada é adicionada
    /// além das que [`Routes`] montou. O IP do par chega como
    /// `ConnectInfo<SocketAddr>`, base de `TrustedProxies` e `IpPolicySet`.
    #[cfg(feature = "serve")]
    pub async fn serve(self, listener: tokio::net::TcpListener) -> std::io::Result<()> {
        axum::serve(
            listener,
            self.router
                .into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
    }
}

/// Builder de rotas.
pub struct Routes<S = ()> {
    router: Router<S>,
    state: S,
    entries: Vec<RouteEntry>,
    matcher: matchit::Router<()>,
    paths: BTreeSet<&'static str>,
    path_owners: BTreeMap<&'static str, OperationId>,
    security: crate::policy::SecurityHeaders,
    methods: Vec<(Method, String, OperationId)>,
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
    asset_prefixes: Vec<&'static str>,
    specials: Vec<crate::special::SpecialFile>,
    auth_challenge: Option<&'static str>,
    canonical_redirects: bool,
    mounted: bool,
}

impl<S> Routes<S>
where
    S: Clone + Send + Sync + 'static,
{
    fn base(state: S) -> Self {
        Self {
            state,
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
            asset_prefixes: Vec::new(),
            specials: Vec::new(),
            auth_challenge: None,
            canonical_redirects: false,
            security: crate::policy::SecurityHeaders::MODERN,
            mounted: false,
        }
    }

    /// Começa vazio com o estado que os handlers recebem.
    #[must_use]
    pub fn new(state: S) -> Self {
        Self::base(state)
    }
}

impl Default for Routes<()> {
    fn default() -> Self {
        Self::base(())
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

    /// Declara o desafio `WWW-Authenticate` das respostas `401`.
    ///
    /// Obrigatório quando existe operação autenticada: a RFC 9110 exige o
    /// challenge, e o valor é do esquema de autenticação do app (`Bearer
    /// realm="api"`), nunca inventado aqui.
    #[must_use]
    pub fn with_auth_challenge(mut self, challenge: &'static str) -> Self {
        self.reject_late_config();
        self.auth_challenge = Some(challenge);
        self
    }

    /// Redireciona requisições cujo `Host` difere da origem canônica (`308`, mesmo path).
    ///
    /// Desligado por default: em desenvolvimento e atrás de proxy o `Host`
    /// legítimo pode diferir da origem pública.
    #[must_use]
    pub fn with_canonical_redirects(mut self) -> Self {
        self.reject_late_config();
        self.canonical_redirects = true;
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
        let auth_challenge = self.auth_challenge;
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
                if let Err(error) = crate::form_method::apply(
                    &mut request,
                    entry.form_method(),
                    entry.budget().body_bytes,
                )
                .await
                {
                    return error.into_response();
                }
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
                    return with_auth_challenge(response, auth_challenge);
                }

                let validator = entry.policy().validator(request.uri());
                if !entry.policy().handler_cache()
                    && let Err(response) = pre_conditional(&entry, &request, validator.as_ref())
                {
                    return with_auth_challenge(response, auth_challenge);
                }

                let nonce = match response_nonce(&entry, nonce_source.as_ref()) {
                    Ok(nonce) => nonce,
                    Err(response) => return with_auth_challenge(response, auth_challenge),
                };
                if let Some(nonce) = &nonce {
                    request.extensions_mut().insert(CspNonce(nonce.clone()));
                }

                let is_head = request.method() == Method::HEAD;
                let static_head = is_head && entry.head_static() && !entry.policy().handler_cache();

                let Ok(permit) = semaphore.try_acquire_owned() else {
                    return with_auth_challenge(
                        RouteError::LimitExceeded {
                            limit: "concurrency",
                            retry_after: None,
                        }
                        .into_response(),
                        auth_challenge,
                    );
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
                    return with_auth_challenge(error.into_response(), auth_challenge);
                }
                let document = response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .is_some_and(|value| value.as_bytes().starts_with(b"text/html"));
                apply_security_headers(&security, document, &mut response);
                let mut response = with_auth_challenge(response, auth_challenge);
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
        let handler = move |headers: HeaderMap, method: Method| {
            let asset = asset.clone();
            async move { serve_revalidated(&asset, &method, &headers, WORKER_CACHE) }
        };
        self.router = self.router.route(SERVICE_WORKER_PATH, get(handler));
        self
    }

    /// Fecha o registry e aplica os fallbacks canônicos.
    #[expect(
        clippy::too_many_lines,
        reason = "finish valida o manifesto inteiro num único ponto"
    )]
    pub fn finish(mut self) -> Result<App<()>, RouteError>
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
            let session_ride = !entry.policy().cookie().is_none()
                || (entry.auth() == AuthRequirement::Authenticated
                    && !MethodProperties::of(entry.method()).safe);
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
        if let Some(challenge) = self.auth_challenge
            && HeaderValue::from_str(challenge).is_err()
        {
            return Err(RouteError::UnsafeManifest {
                reason: "desafio de autenticação inválido",
            });
        }
        if let Some(origin) = self.canonical_origin {
            let valid = canonical_parts(origin).is_some_and(|(scheme, authority)| {
                let default = default_port(scheme);
                split_host_port(authority, default).is_some_and(|(host, _)| match scheme {
                    "https" => true,
                    "http" => {
                        host.eq_ignore_ascii_case("localhost")
                            || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
                    }
                    _ => false,
                })
            });
            if !valid {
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

        let specials = crate::special::compile(self.specials, &registry, self.canonical_origin)?;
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
            let handler = move |headers: HeaderMap, method: Method| {
                let asset = Arc::clone(&asset);
                async move {
                    serve_revalidated(&asset, &method, &headers, crate::special::SPECIAL_CACHE)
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

        let security = Arc::new(self.security.to_headers(self.canonical_origin));
        let fallback_security = Arc::clone(&security);
        let cors_origins = Arc::clone(&origins_by_path);
        let preflight_origins = Arc::clone(&origins_by_path);
        let router = router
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
                let origins = Arc::clone(&preflight_origins);
                async move {
                    if MethodFilter::try_from(request.method().clone()).is_err() {
                        let mut response = StatusCode::NOT_IMPLEMENTED.into_response();
                        apply_security_headers(&security, false, &mut response);
                        return response;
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
                    apply_security_headers(&security, false, &mut response);
                    response
                }
            });

        // Barra final e origem canônica: redireciona antes de casar a rota, para que a
        // variante nunca exista como segunda representação indexável.
        let matcher = Arc::new(self.matcher);
        let canonical = self.canonical_origin.filter(|_| self.canonical_redirects);
        let middleware_preloads = preloads;
        let middleware_origins = cors_origins;
        let router = router.layer(axum::middleware::from_fn(
            move |request: Request, next: axum::middleware::Next| {
                let matcher = Arc::clone(&matcher);
                let preloads = Arc::clone(&middleware_preloads);
                let origins = Arc::clone(&middleware_origins);
                async move {
                    let path = request.uri().path().to_owned();
                    let origin = request.headers().get(header::ORIGIN).cloned();
                    if let Some(response) = canonical_redirect(&request, &matcher, canonical) {
                        return response;
                    }
                    let mut response = next.run(request).await;
                    if let Some(origin) = origin
                        && let Ok(origin_text) = origin.to_str()
                        && let Ok(matched) = origins.at(&path)
                    {
                        cors_headers(
                            response.headers_mut(),
                            matched.value.as_slice(),
                            origin_text,
                        );
                    }
                    if response.status().is_success()
                        && response
                            .headers()
                            .get(header::CONTENT_TYPE)
                            .is_some_and(|value| value.as_bytes().starts_with(b"text/html"))
                        && let Some(value) = preloads.at(&path).ok().map(|matched| matched.value)
                    {
                        response
                            .headers_mut()
                            .entry(header::LINK)
                            .or_insert_with(|| value.clone());
                    }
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

        let is_safe = MethodProperties::of(request.method()).safe;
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
            if let Err(mut error) = limiter.check(&key, policy) {
                if let RouteError::LimitExceeded { retry_after, .. } = &mut error
                    && retry_after.is_none()
                {
                    *retry_after = policy.retry_after;
                }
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

/// Acrescenta o desafio `WWW-Authenticate` a uma resposta `401`.
fn with_auth_challenge(mut response: Response, challenge: Option<&'static str>) -> Response {
    if response.status() == StatusCode::UNAUTHORIZED
        && let Some(challenge) = challenge
    {
        response
            .headers_mut()
            .entry(header::WWW_AUTHENTICATE)
            .or_insert_with(|| HeaderValue::from_static(challenge));
    }
    response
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

/// Path fixo do service worker: mudar quebra o registro no navegador.
pub const SERVICE_WORKER_PATH: &str = "/sw.js";

/// Cache do service worker: revalidação curta, nunca `immutable`.
const WORKER_CACHE: HeaderValue = HeaderValue::from_static("no-cache");

/// Resposta revalidável: `ETag` do conteúdo, `HEAD` sem corpo, sem `Range`.
fn serve_revalidated(
    asset: &crate::asset::Asset,
    method: &Method,
    headers: &HeaderMap,
    cache: HeaderValue,
) -> Response {
    if let Some(value) = headers.get(header::IF_NONE_MATCH)
        && etag_matches(value, asset.etag(), false)
    {
        let mut response = Response::new(axum::body::Body::empty());
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        let out = response.headers_mut();
        out.insert(header::ETAG, asset.etag_header().clone());
        out.insert(header::CACHE_CONTROL, cache);
        return response;
    }
    let mut response = if *method == Method::HEAD {
        Response::new(axum::body::Body::empty())
    } else {
        Response::new(axum::body::Body::from(asset.bytes().clone()))
    };
    let out = response.headers_mut();
    out.insert(header::ETAG, asset.etag_header().clone());
    out.insert(header::CACHE_CONTROL, cache);
    out.insert(header::CONTENT_TYPE, asset.content_type().clone());
    out.insert(header::CONTENT_LENGTH, asset.length_header().clone());
    out.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

/// `OPTIONS` automático: `204` com `Allow` completo e CORS só para origem declarada.
fn preflight(
    request: &Request,
    methods: &[Method],
    origins: &[OriginPolicy],
    security: &SecurityValues,
) -> Response {
    let allow = allow_value(methods);
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::NO_CONTENT;
    {
        let headers = response.headers_mut();
        if let Ok(value) = HeaderValue::from_str(&allow) {
            headers.insert(header::ALLOW, value);
        }
        if let Some(origin) = request
            .headers()
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok())
            && origins.iter().any(|policy| policy.allows(origin))
        {
            if let Ok(value) = HeaderValue::from_str(origin) {
                headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
            }
            headers.insert(header::VARY, HeaderValue::from_static("Origin"));
            if let Ok(value) = HeaderValue::from_str(&allow) {
                headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, value);
            }
            if let Some(requested) = request
                .headers()
                .get(header::ACCESS_CONTROL_REQUEST_HEADERS)
            {
                headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, requested.clone());
            }
            headers.insert(
                header::ACCESS_CONTROL_MAX_AGE,
                HeaderValue::from_static("600"),
            );
        }
    }
    apply_security_headers(security, false, &mut response);
    response
}

/// `308` para a variante canônica do path e, quando pedido, da origem.
fn canonical_redirect(
    request: &Request,
    matcher: &matchit::Router<()>,
    canonical: Option<&'static str>,
) -> Option<Response> {
    if let Some(origin) = canonical {
        let actual = request
            .uri()
            .authority()
            .map(Authority::as_str)
            .or_else(|| {
                request
                    .headers()
                    .get(header::HOST)
                    .and_then(|value| value.to_str().ok())
            });
        if actual.is_some_and(|actual| !origin_matches(origin, actual)) {
            return Some(redirect_response(format!(
                "{origin}{}{}",
                request.uri().path(),
                query_suffix(request.uri())
            )));
        }
    }
    let path = request.uri().path();
    if path == "/" {
        return None;
    }
    let alternate = match path.strip_suffix('/') {
        Some(trimmed) if !trimmed.is_empty() && !trimmed.ends_with('/') => trimmed.to_owned(),
        Some(_) => return None,
        None => format!("{path}/"),
    };
    if matcher.at(path).is_ok() || matcher.at(&alternate).is_err() {
        return None;
    }
    Some(redirect_response(format!(
        "{alternate}{}",
        query_suffix(request.uri())
    )))
}

fn canonical_parts(origin: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = origin.split_once("://")?;
    if rest.is_empty() || rest.contains(['/', '?', '#']) {
        return None;
    }
    Some((scheme, rest))
}

fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    }
}

fn split_host_port(value: &str, default: Option<u16>) -> Option<(&str, Option<u16>)> {
    let value = value.trim();
    if value.is_empty() || value.contains('@') {
        return None;
    }
    let (host, port) = if let Some(rest) = value.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after {
            "" => None,
            after => Some(after.strip_prefix(':')?),
        };
        (host, port)
    } else if let Some((host, port)) = value.rsplit_once(':') {
        if host.contains(':') {
            return None;
        }
        (host, Some(port))
    } else {
        (value, None)
    };
    if host.is_empty() {
        return None;
    }
    let port = match port {
        Some(port) => Some(port.parse::<u16>().ok()?),
        None => None,
    };
    Some((host, port.filter(|port| Some(*port) != default)))
}

fn origin_matches(origin: &str, actual: &str) -> bool {
    let Some((scheme, expected)) = canonical_parts(origin) else {
        return false;
    };
    let default = default_port(scheme);
    let Some((expected_host, expected_port)) = split_host_port(expected, default) else {
        return false;
    };
    let Some((actual_host, actual_port)) = split_host_port(actual, default) else {
        return false;
    };
    host_eq(expected_host, actual_host) && expected_port == actual_port
}

fn host_eq(left: &str, right: &str) -> bool {
    match (left.parse::<IpAddr>(), right.parse::<IpAddr>()) {
        (Ok(left), Ok(right)) => left == right,
        _ => left.eq_ignore_ascii_case(right),
    }
}

/// Query da URI com `?`, quando existe.
fn query_suffix(uri: &Uri) -> String {
    uri.query()
        .map_or(String::new(), |query| format!("?{query}"))
}

/// `308` para uma localização já validada.
fn redirect_response(location: String) -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::PERMANENT_REDIRECT;
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}

/// `as` do `Link: rel=preload` derivado da extensão do asset.
fn preload_as(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("js" | "mjs") => "script",
        Some("css") => "style",
        Some("png" | "jpg" | "jpeg" | "webp" | "avif" | "gif") => "image",
        Some("woff" | "woff2") => "font",
        _ => "fetch",
    }
}

/// Valor de `Allow` na ordem canônica, com `HEAD` junto de `GET`.
fn allow_value(methods: &[Method]) -> String {
    let mut names: Vec<&str> = Vec::with_capacity(methods.len().saturating_add(3));
    for method in methods {
        names.push(method.as_str());
        if *method == Method::GET {
            names.push("HEAD");
        }
    }
    // `OPTIONS` é respondido automaticamente quando a rota não o declara.
    if !names.contains(&"OPTIONS") {
        names.push("OPTIONS");
    }
    names.sort_unstable();
    names.dedup();
    names.join(", ")
}
/// Acrescenta um token a `Vary` sem duplicar o que já está declarado.
fn append_vary(headers: &mut HeaderMap, token: &str) {
    let already = headers.get_all(header::VARY).iter().any(|value| {
        value.to_str().is_ok_and(|text| {
            text.split(',')
                .any(|item| item.trim().eq_ignore_ascii_case(token))
        })
    });
    if already {
        return;
    }
    match headers
        .get(header::VARY)
        .and_then(|value| value.to_str().ok())
    {
        Some(current) => {
            if let Ok(value) = HeaderValue::from_str(&format!("{current}, {token}")) {
                headers.insert(header::VARY, value);
            }
        }
        None => {
            if let Ok(value) = HeaderValue::from_str(token) {
                headers.insert(header::VARY, value);
            }
        }
    }
}

/// Emite CORS para origem declarada e registra que a resposta varia por `Origin`.
fn cors_headers(headers: &mut HeaderMap, origins: &[OriginPolicy], origin: &str) {
    let allowed = origins.iter().any(|policy| policy.allows(origin));
    if let (true, Ok(value)) = (allowed, HeaderValue::from_str(origin)) {
        headers
            .entry(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .or_insert(value);
    }
    append_vary(headers, "Origin");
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
    if !entry.policy().handler_cache() {
        if !entry.policy().content_type().starts_with("text/html") {
            return Ok(None);
        }
        let Some(source) = nonce_source else {
            return Err(RouteError::UnsafeManifest {
                reason: "HTML sem fonte de nonce",
            }
            .into_response());
        };
        return source
            .nonce()
            .map(Some)
            .map_err(IntoResponse::into_response);
    }
    // Com `HANDLER_CACHE` o tipo real só é conhecido depois do handler: o nonce
    // é oferecido ao handler quando existe fonte, e a CSP degrada sem ele.
    nonce_source.map_or_else(
        || Ok(None),
        |source| {
            source
                .nonce()
                .map(Some)
                .map_err(IntoResponse::into_response)
        },
    )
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
        .unwrap_or_else(|_| {
            RouteError::LimitExceeded {
                limit: "duration",
                retry_after: None,
            }
            .into_response()
        })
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

    struct HandlerHtml;

    impl Sealed for HandlerHtml {}

    impl RouteSpec for HandlerHtml {
        const OP: OperationId = OperationId::from_static("handler_html");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const CACHE: CachePlan = CachePlan::PRIVATE;
        const HANDLER_CACHE: bool = true;
        const CONTENT_TYPE: &'static str = "application/octet-stream";
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    async fn handler_html(_params: ItemParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from("<p>ok</p>"))
            .expect("response")
    }

    fn app() -> App {
        Routes::default()
            .mount::<ItemParams, _, _>(show_item)
            .finish()
            .expect("app")
    }

    #[derive(Clone, Default)]
    struct Counter(Arc<AtomicUsize>);

    #[derive(Clone, Debug, Deserialize)]
    struct CountParams;

    impl<S> FromRequestParts<S> for CountParams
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

    impl PathParams for CountParams {
        const PATH: &'static str = "/count";

        fn to_uri(&self) -> Uri {
            Uri::from_static("/count")
        }
    }

    impl Sealed for CountParams {}

    impl RouteSpec for CountParams {
        const OP: OperationId = OperationId::from_static("count");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        type Params = Self;
        type Body = ();
        type Output = http::Response<Body>;
    }

    async fn count(State(counter): State<Counter>) -> http::Response<Body> {
        counter.0.fetch_add(1, Ordering::SeqCst);
        http::Response::builder()
            .status(StatusCode::OK)
            .body(Body::from("1"))
            .expect("response")
    }

    #[tokio::test]
    async fn stateful_app_is_built_with_state() {
        let counter = Counter::default();
        let app = Routes::new(counter.clone())
            .mount::<CountParams, _, _>(count)
            .finish()
            .expect("app");
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/count")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(counter.0.load(Ordering::SeqCst), 1);
    }

    crate::get_route! {
        /// Rota gerada pela macro mínima.
        #[derive(Clone, Debug, Deserialize)]
        MacroParams, "/macro", "macro.route"
    }

    async fn macro_route(_params: MacroParams) -> Response {
        (StatusCode::OK, "ok").into_response()
    }

    #[tokio::test]
    async fn get_route_macro_declares_the_contract() {
        let app = Routes::default()
            .mount::<MacroParams, _, _>(macro_route)
            .finish()
            .expect("app");
        let response = request(&app, Request::builder().uri("/macro")).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, "ok");
    }

    crate::params!(CtxParams, "/ctx");

    crate::route! {
        CtxParams, "ctx.route";
        method: Method::POST,
        auth: AuthRequirement::Public,
        effect: EffectClass::Mutating,
        body: (),
        output: Response,
        content_type: "application/json";
    }

    async fn ctx_route(mut ctx: Ctx<CtxParams>) -> RouteResult<Response> {
        let method = ctx.method().clone();
        let cookie = ctx.cookie("__Host-session").unwrap_or("none").to_owned();
        let query: BTreeMap<String, String> = ctx.query().await?;
        let body: serde_json::Value = ctx.json().await?;
        Ok((
            StatusCode::OK,
            format!("{method} {} {} {cookie}", query["x"], body["a"]),
        )
            .into_response())
    }

    #[tokio::test]
    async fn ctx_bundles_params_query_body_and_metadata() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<CtxParams, _, _>(ctx_route)
            .finish()
            .expect("app");
        let response = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/ctx?x=1")
                .header(header::ORIGIN, "https://example.com")
                .header(header::COOKIE, "__Host-session=abc; other=1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"a":2}"#))
                .expect("request"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, "POST 1 2 abc");
    }

    #[tokio::test]
    async fn ctx_maps_malformed_json_to_route_error() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<CtxParams, _, _>(ctx_route)
            .finish()
            .expect("app");
        let response = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/ctx?x=1")
                .header(header::ORIGIN, "https://example.com")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{"))
                .expect("request"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let envelope = body_text(response).await;
        assert!(envelope.contains("json inválido"), "{envelope}");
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
        let app = Routes::default()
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
            Some("OPTIONS, POST")
        );
    }

    struct CrossOrigin;

    impl Sealed for CrossOrigin {}

    impl RouteSpec for CrossOrigin {
        const OP: OperationId = OperationId::from_static("cross_origin");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]);
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    struct FormRoute;

    impl Sealed for FormRoute {}

    impl RouteSpec for FormRoute {
        const OP: OperationId = OperationId::from_static("form_item");
        const METHOD: Method = Method::POST;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::Mutating;
        const FORM_METHOD: crate::contract::FormMethod =
            crate::contract::FormMethod::PUT_PATCH_DELETE;
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    async fn echo_method(_params: ItemParams, method: Method) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(method.as_str().to_owned()))
            .expect("response")
    }

    #[derive(Clone, Debug, Deserialize)]
    struct TeapotParams;

    impl<S> FromRequestParts<S> for TeapotParams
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

    impl PathParams for TeapotParams {
        const PATH: &'static str = "/teapot";

        fn to_uri(&self) -> Uri {
            Uri::from_static("/teapot")
        }
    }

    impl Sealed for TeapotParams {}

    struct TeapotRoute;

    impl Sealed for TeapotRoute {}

    impl RouteSpec for TeapotRoute {
        const OP: OperationId = OperationId::from_static("teapot");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const CACHE: CachePlan = CachePlan::NO_STORE;
        type Params = TeapotParams;
        type Body = ();
        type Output = crate::teapot::Teapot;
    }

    async fn teapot_handler(_params: TeapotParams) -> http::Response<crate::contract::BytesBody> {
        crate::contract::Project::project(crate::teapot::Teapot)
    }

    struct FixedNonce;

    impl NonceSource for FixedNonce {
        fn nonce(&self) -> Result<String, RouteError> {
            Ok("test-nonce".to_owned())
        }
    }

    struct PreloadRoute;

    impl Sealed for PreloadRoute {}

    impl RouteSpec for PreloadRoute {
        const OP: OperationId = OperationId::from_static("preload_page");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const PRELOAD: &'static [&'static str] = &["/assets/app.js"];
        const CONTENT_TYPE: &'static str = "text/html; charset=utf-8";
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    async fn html_page(_params: ItemParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from("<p>ok</p>"))
            .expect("response")
    }

    struct SpeculationRoute;

    impl Sealed for SpeculationRoute {}

    impl RouteSpec for SpeculationRoute {
        const OP: OperationId = OperationId::from_static("speculation_page");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const SPECULATION_RULES: Option<&'static str> = Some("/assets/rules.json");
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    struct DenyAuth;

    impl Authorizer for DenyAuth {
        fn authorize(&self, _context: &AuthContext<'_>) -> Result<(), RouteError> {
            Err(RouteError::Unauthenticated)
        }
    }

    struct SecureGet;

    impl Sealed for SecureGet {}

    impl RouteSpec for SecureGet {
        const OP: OperationId = OperationId::from_static("secure_get");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Authenticated;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        type Params = ItemParams;
        type Body = ();
        type Output = http::Response<Body>;
    }

    struct DenyLimit;

    impl RateLimiter for DenyLimit {
        fn check(&self, _key: &RateKey<'_>, _policy: RateLimitPolicy) -> Result<(), RouteError> {
            Err(RouteError::LimitExceeded {
                limit: "rate",
                retry_after: None,
            })
        }
    }

    async fn request(app: &App, builder: http::request::Builder) -> Response {
        request_with(app, builder.body(Body::empty()).expect("request")).await
    }

    async fn request_with(app: &App, request: Request) -> Response {
        app.clone()
            .into_axum()
            .oneshot(request)
            .await
            .expect("response")
    }

    #[tokio::test]
    async fn options_is_automatic_with_complete_allow() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<Mutate, _, _>(mutate_item)
            .finish()
            .expect("app");
        let response = request(
            &app,
            Request::builder().method(Method::OPTIONS).uri("/items/1"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            response
                .headers()
                .get(header::ALLOW)
                .and_then(|v| v.to_str().ok()),
            Some("OPTIONS, POST")
        );
        assert!(
            !response
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
        );
    }

    #[tokio::test]
    async fn preflight_answers_only_declared_origin() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<CrossOrigin, _, _>(show_item)
            .finish()
            .expect("app");
        for (origin, expected) in [
            ("https://api.example", true),
            ("https://evil.example", false),
        ] {
            let response = request(
                &app,
                Request::builder()
                    .method(Method::OPTIONS)
                    .uri("/items/1")
                    .header(header::ORIGIN, origin)
                    .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
                    .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type"),
            )
            .await;
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
            assert_eq!(
                response
                    .headers()
                    .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN),
                expected,
                "{origin}"
            );
            if expected {
                assert_eq!(
                    response.headers()[header::ACCESS_CONTROL_ALLOW_METHODS],
                    "GET, HEAD, OPTIONS"
                );
                assert_eq!(
                    response.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS],
                    "content-type"
                );
            }
        }
    }

    #[tokio::test]
    async fn cors_headers_cover_the_actual_response() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<CrossOrigin, _, _>(show_item)
            .finish()
            .expect("app");
        for (origin, allowed) in [
            ("https://api.example", true),
            ("https://evil.example", false),
        ] {
            let response = request(
                &app,
                Request::builder()
                    .uri("/items/1")
                    .header(header::ORIGIN, origin),
            )
            .await;
            assert_eq!(
                response
                    .headers()
                    .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                    .and_then(|value| value.to_str().ok()),
                allowed.then_some(origin),
                "{origin}"
            );
            assert!(
                response
                    .headers()
                    .get_all(header::VARY)
                    .iter()
                    .any(|value| value
                        .to_str()
                        .is_ok_and(|text| text.split(',').any(|item| item.trim() == "Origin"))),
                "{origin}"
            );
        }
    }

    #[tokio::test]
    async fn handler_cache_html_still_receives_csp() {
        let app = Routes::default()
            .with_nonce_source(Arc::new(FixedNonce))
            .mount::<HandlerHtml, _, _>(handler_html)
            .finish()
            .expect("app");
        let response = request(&app, Request::builder().uri("/items/1")).await;
        assert_eq!(response.status(), StatusCode::OK);
        let csp = response
            .headers()
            .get(header::CONTENT_SECURITY_POLICY)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        assert!(csp.contains("script-src"), "{csp}");
        assert!(csp.contains("nonce-test-nonce"), "{csp}");
    }

    #[tokio::test]
    async fn trailing_slash_redirects_permanently() {
        let response = request(&app(), Request::builder().uri("/items/1/?tab=2")).await;
        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(response.headers()[header::LOCATION], "/items/1?tab=2");
    }

    #[tokio::test]
    async fn canonical_host_redirects_only_when_asked() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .with_canonical_redirects()
            .mount::<ItemParams, _, _>(show_item)
            .finish()
            .expect("app");
        let response = request(
            &app,
            Request::builder()
                .uri("/items/1")
                .header(header::HOST, "www.example.com"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            response.headers()[header::LOCATION],
            "https://example.com/items/1"
        );
        let kept = request(
            &app,
            Request::builder()
                .uri("/items/1")
                .header(header::HOST, "example.com"),
        )
        .await;
        assert_eq!(kept.status(), StatusCode::OK);

        let ported = Routes::default()
            .with_canonical_origin("http://127.0.0.1:26600")
            .with_canonical_redirects()
            .mount::<ItemParams, _, _>(show_item)
            .finish()
            .expect("app");
        let kept = request(
            &ported,
            Request::builder()
                .uri("/items/1")
                .header(header::HOST, "127.0.0.1:26600"),
        )
        .await;
        assert_eq!(kept.status(), StatusCode::OK);
        let redirected = request(
            &ported,
            Request::builder()
                .uri("/items/1")
                .header(header::HOST, "127.0.0.1:9999"),
        )
        .await;
        assert_eq!(redirected.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            redirected.headers()[header::LOCATION],
            "http://127.0.0.1:26600/items/1"
        );
    }

    #[tokio::test]
    async fn canonical_origin_normalizes_default_port_and_case() {
        let app = Routes::<()>::default()
            .with_canonical_origin("https://example.com")
            .with_canonical_redirects()
            .mount::<ItemParams, _, _>(show_item)
            .finish()
            .expect("app");
        for host in ["example.com:443", "EXAMPLE.COM:443"] {
            let kept = request(
                &app,
                Request::builder()
                    .uri("/items/1")
                    .header(header::HOST, host),
            )
            .await;
            assert_eq!(kept.status(), StatusCode::OK, "{host}");
        }
        let redirected = request(
            &app,
            Request::builder()
                .uri("/items/1")
                .header(header::HOST, "example.com:444"),
        )
        .await;
        assert_eq!(redirected.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(
            redirected.headers()[header::LOCATION],
            "https://example.com/items/1"
        );
    }

    #[test]
    fn canonical_origin_rejects_path_and_lookalike_host() {
        for origin in [
            "https://example.com/",
            "https://example.com/path",
            "http://localhost.evil.test",
            "https://user@example.com",
        ] {
            let result = Routes::<()>::default()
                .with_canonical_origin(origin)
                .finish();
            assert!(
                matches!(result, Err(RouteError::UnsafeManifest { .. })),
                "{origin}"
            );
        }
    }

    #[tokio::test]
    async fn form_method_override_is_opt_in_and_semantic() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<FormRoute, _, _>(echo_method)
            .finish()
            .expect("app");
        let overridden = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/items/1")
                .header(header::ORIGIN, "https://example.com")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("_method=put"))
                .expect("request"),
        )
        .await;
        assert_eq!(overridden.status(), StatusCode::OK);
        assert_eq!(body_text(overridden).await, "PUT");
        let multipart = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/items/1")
                .header(header::ORIGIN, "https://example.com")
                .header(
                    header::CONTENT_TYPE,
                    "multipart/form-data; boundary=b",
                )
                .body(Body::from(
                    "--b\r\nContent-Disposition: form-data; name=\"_method\"\r\n\r\ndelete\r\n--b--\r\n",
                ))
                .expect("request"),
        )
        .await;
        assert_eq!(multipart.status(), StatusCode::OK);
        assert_eq!(body_text(multipart).await, "DELETE");
        let refused = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/items/1")
                .header(header::ORIGIN, "https://example.com")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("_method=get"))
                .expect("request"),
        )
        .await;
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn form_method_stays_post_without_declaration() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<Mutate, _, _>(echo_method_mutate)
            .finish()
            .expect("app");
        let response = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/items/1")
                .header(header::ORIGIN, "https://example.com")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("_method=put"))
                .expect("request"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, "POST");
    }

    async fn echo_method_mutate(params: ItemParams, method: Method) -> http::Response<Body> {
        echo_method(params, method).await
    }

    #[tokio::test]
    async fn teapot_is_a_normal_route() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<TeapotRoute, _, _>(teapot_handler)
            .finish()
            .expect("app");
        let get = request(&app, Request::builder().uri("/teapot?x=%3Cscript%3E")).await;
        assert_eq!(get.status(), StatusCode::IM_A_TEAPOT);
        assert_eq!(
            get.headers()[header::CONTENT_TYPE],
            "text/plain; charset=utf-8"
        );
        assert_eq!(get.headers()[header::CONTENT_LENGTH], "13");
        assert_eq!(get.headers()[header::CACHE_CONTROL], "no-store");
        assert!(!get.headers().contains_key(header::LOCATION));
        assert!(!get.headers().contains_key(header::SET_COOKIE));
        assert_eq!(body_text(get).await, "I'm a teapot.");
        let head = request(&app, Request::builder().method(Method::HEAD).uri("/teapot")).await;
        assert_eq!(head.status(), StatusCode::IM_A_TEAPOT);
        assert_eq!(head.headers()[header::CONTENT_LENGTH], "13");
        assert_eq!(body_text(head).await, "");
        let post = request(&app, Request::builder().method(Method::POST).uri("/teapot")).await;
        assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(post.headers()[header::ALLOW], "GET, HEAD, OPTIONS");
        let missing = request(&app, Request::builder().uri("/missing")).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        let options = request(
            &app,
            Request::builder().method(Method::OPTIONS).uri("/teapot"),
        )
        .await;
        assert_eq!(options.status(), StatusCode::NO_CONTENT);
        assert_eq!(options.headers()[header::ALLOW], "GET, HEAD, OPTIONS");
    }

    #[tokio::test]
    async fn unauthorized_carries_www_authenticate() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .with_authorizer(Arc::new(DenyAuth))
            .with_auth_challenge("Bearer realm=\"api\"")
            .mount::<SecureGet, _, _>(show_item)
            .finish()
            .expect("app");
        let response = request(&app, Request::builder().uri("/items/1")).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            response.headers()[header::WWW_AUTHENTICATE],
            "Bearer realm=\"api\""
        );
    }

    #[tokio::test]
    async fn retry_after_comes_from_policy() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .with_rate_limit(
                RateLimitPolicy::new(1, 1).with_retry_after(std::time::Duration::from_secs(7)),
                Arc::new(DenyLimit),
            )
            .mount::<ItemParams, _, _>(show_item)
            .finish()
            .expect("app");
        let response = request(&app, Request::builder().uri("/items/1")).await;
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(response.headers()[header::RETRY_AFTER], "7");
    }

    #[tokio::test]
    async fn service_worker_is_revalidated() {
        let asset = crate::asset::Asset::new(
            "self.addEventListener('install', () => {});",
            "text/javascript",
            None,
        )
        .expect("asset");
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<ItemParams, _, _>(show_item)
            .service_worker(asset)
            .finish()
            .expect("app");
        let router = app.into_axum();
        let first = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/sw.js")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(first.headers()[header::CACHE_CONTROL], "no-cache");
        assert_eq!(first.headers()[header::CONTENT_TYPE], "text/javascript");
        let etag = first.headers()[header::ETAG].clone();
        let second = router
            .oneshot(
                Request::builder()
                    .uri("/sw.js")
                    .header(header::IF_NONE_MATCH, etag)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(second.status(), StatusCode::NOT_MODIFIED);
    }

    #[tokio::test]
    async fn preload_link_only_for_static_asset() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .with_nonce_source(Arc::new(FixedNonce))
            .assets("/assets", asset_manifest())
            .mount::<PreloadRoute, _, _>(html_page)
            .finish()
            .expect("app");
        let response = request(&app, Request::builder().uri("/items/1")).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::LINK],
            "</assets/app.js>; rel=preload; as=script"
        );
    }

    #[tokio::test]
    async fn speculation_rules_header_is_declared() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<SpeculationRoute, _, _>(show_item)
            .finish()
            .expect("app");
        let response = request(&app, Request::builder().uri("/items/1")).await;
        assert_eq!(
            response.headers()["speculation-rules"],
            "\"/assets/rules.json\""
        );
    }

    #[tokio::test]
    async fn response_headers_are_written_once() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<ItemParams, _, _>(show_item)
            .finish()
            .expect("app");
        let response = request(&app, Request::builder().uri("/items/1")).await;
        for name in [
            header::CONTENT_TYPE,
            header::CACHE_CONTROL,
            header::ETAG,
            header::X_CONTENT_TYPE_OPTIONS,
            header::CONTENT_SECURITY_POLICY,
            header::REFERRER_POLICY,
            header::VARY,
        ] {
            assert!(
                response.headers().get_all(&name).iter().count() <= 1,
                "{name} escrito duas vezes"
            );
        }
    }

    #[test]
    fn method_properties_are_single_source() {
        assert!(MethodProperties::of(&Method::GET).safe);
        assert!(MethodProperties::of(&Method::OPTIONS).safe);
        assert!(!MethodProperties::of(&Method::POST).safe);
        assert!(MethodProperties::of(&Method::PUT).idempotent);
        assert!(!MethodProperties::of(&Method::POST).idempotent);
    }

    #[tokio::test]
    async fn special_files_are_served_from_registry() {
        let app = Routes::default()
            .with_canonical_origin("https://example.com")
            .mount::<ItemParams, _, _>(show_item)
            .special(crate::special::SpecialFile::robots())
            .special(crate::special::SpecialFile::sitemap())
            .finish()
            .expect("app");
        let robots = request(&app, Request::builder().uri("/robots.txt")).await;
        assert_eq!(robots.status(), StatusCode::OK);
        assert_eq!(
            robots.headers()[header::CONTENT_TYPE],
            "text/plain; charset=utf-8"
        );
        assert_eq!(
            robots.headers()[header::CACHE_CONTROL],
            "public, max-age=300"
        );
        let etag = robots.headers()[header::ETAG].clone();
        let text = body_text(robots).await;
        assert!(text.contains("User-agent: *"));
        assert!(text.contains("Sitemap: https://example.com/sitemap.xml"));
        let head = request(
            &app,
            Request::builder().method(Method::HEAD).uri("/robots.txt"),
        )
        .await;
        assert_eq!(head.status(), StatusCode::OK);
        assert_eq!(body_text(head).await, "");
        let revalidated = request(
            &app,
            Request::builder()
                .uri("/robots.txt")
                .header(header::IF_NONE_MATCH, etag),
        )
        .await;
        assert_eq!(revalidated.status(), StatusCode::NOT_MODIFIED);
        let options = request(
            &app,
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/robots.txt"),
        )
        .await;
        assert_eq!(options.status(), StatusCode::NO_CONTENT);
        assert_eq!(options.headers()[header::ALLOW], "GET, HEAD, OPTIONS");
        let missing = request(&app, Request::builder().uri("/.well-known/unknown.json")).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn duplicate_special_path_fails_boot() {
        let result = Routes::<()>::default()
            .mount::<ItemParams, _, _>(show_item)
            .special(crate::special::SpecialFile::declared(
                crate::special::SpecialPath::LlmsTxt,
                "a",
            ))
            .special(crate::special::SpecialFile::declared(
                crate::special::SpecialPath::LlmsTxt,
                "b",
            ))
            .finish();
        assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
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

        let result = Routes::<()>::default()
            .mount::<Secured, _, _>(show_item)
            .finish();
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
        let app = Routes::default()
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
        let app = Routes::default()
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
        let app = Routes::default()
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
        let app = Routes::default()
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
        let app = Routes::default()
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

    #[cfg(feature = "serve")]
    #[tokio::test]
    async fn serve_exposes_peer_ip() {
        #[derive(Clone, Debug, Deserialize)]
        struct PeerParams;

        impl<S> FromRequestParts<S> for PeerParams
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

        impl PathParams for PeerParams {
            const PATH: &'static str = "/peer";

            fn to_uri(&self) -> Uri {
                Uri::from_static("/peer")
            }
        }

        impl Sealed for PeerParams {}

        impl RouteSpec for PeerParams {
            const OP: OperationId = OperationId::from_static("peer.ip");
            const METHOD: Method = Method::GET;
            const AUTH: AuthRequirement = AuthRequirement::Public;
            const EFFECT: EffectClass = EffectClass::ReadOnly;
            type Params = Self;
            type Body = ();
            type Output = Response;
        }

        async fn peer(ClientIp(ip): ClientIp) -> Response {
            ip.map_or_else(|| "none".to_owned(), |ip| ip.to_string())
                .into_response()
        }

        let app = Routes::default()
            .mount::<PeerParams, _, _>(peer)
            .finish()
            .expect("app");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let addr = listener.local_addr().expect("addr");
        let server = tokio::spawn(app.serve(listener));
        let response = tokio::task::spawn_blocking(move || {
            use std::io::{Read as _, Write as _};
            let mut stream = std::net::TcpStream::connect(addr).expect("connect");
            stream
                .write_all(b"GET /peer HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .expect("write");
            let mut out = String::new();
            stream.read_to_string(&mut out).expect("read");
            out
        })
        .await
        .expect("client");
        assert!(response.ends_with("127.0.0.1"), "{response}");
        server.abort();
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

        let result = Routes::<()>::default()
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
        let app = Routes::default()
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
        let result = Routes::<()>::default()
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
        Routes::default()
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
    async fn asset_mount_at_root_serves_decoded_keys() {
        let app = Routes::<()>::default()
            .mount::<StreamingParams, _, _>(stream_one)
            .assets("/", asset_manifest())
            .finish()
            .expect("app");
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/css/app.css")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("text/css")
        );
        let traversal = app
            .oneshot(
                Request::builder()
                    .uri("/%2e%2e/secret")
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(traversal.status(), StatusCode::NOT_FOUND);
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
        let app = Routes::default()
            .with_authorizer(Arc::new(AllowAll))
            .with_auth_challenge("Bearer realm=\"test\"")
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
        let app = Routes::default()
            .with_authorizer(Arc::new(AllowAll))
            .with_auth_challenge("Bearer realm=\"test\"")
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
        let result = Routes::<()>::default()
            .with_authorizer(Arc::new(AllowAll))
            .mount::<StrictMutate, _, _>(mutate_item)
            .finish();
        assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
    }

    #[tokio::test]
    async fn security_headers_cover_route_and_fallback() {
        let app = Routes::default()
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
