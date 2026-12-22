#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::*;

pub type BoxedMiddlewareFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), RouteError>> + Send + 'a>>;

#[derive(Clone, Debug, Deserialize)]
pub struct ItemParams {
    pub id: String,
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
    type Query = ();
    type Output = http::Response<Body>;
}

pub struct Mutate;

impl Sealed for Mutate {}

impl RouteSpec for Mutate {
    const OP: OperationId = OperationId::from_static("mutate_item");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn show_item(_params: ItemParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .expect("response")
}

pub async fn mutate_item(_params: ItemParams) -> http::Response<Body> {
    show_item(ItemParams { id: "1".to_owned() }).await
}

pub struct OverrideSpec;

impl Sealed for OverrideSpec {}

impl RouteSpec for OverrideSpec {
    const OP: OperationId = OperationId::from_static("override_header");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn override_item(_params: ItemParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .header("x-owner", "handler")
        .body(Body::from("{}"))
        .expect("response")
}

pub struct HandlerHtml;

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
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn handler_html(_params: ItemParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Body::from("<p>ok</p>"))
        .expect("response")
}

pub fn app() -> App {
    Routes::new(())
        .mount_raw::<ItemParams, _, _>(show_item)
        .finish()
        .expect("app")
}

#[derive(Clone, Default)]
pub struct Counter(pub Arc<AtomicUsize>);

#[derive(Clone, Debug, Deserialize)]
pub struct CountParams;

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
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn count(State(counter): State<Counter>) -> http::Response<Body> {
    counter.0.fetch_add(1, Ordering::SeqCst);
    http::Response::builder()
        .status(StatusCode::OK)
        .body(Body::from("1"))
        .expect("response")
}

/// Rota gerada pela anotação mínima.
#[crate::route(GET, "/macro", "macro.route", handler = macro_route, auth = public)]
#[derive(Clone, Debug, Deserialize)]
pub struct MacroParams;

pub async fn macro_route(_ctx: Ctx<MacroParams>) -> RouteResult {
    Ok((StatusCode::OK, "ok").into_response())
}

#[crate::route(POST, "/ctx", "ctx.route", handler = ctx_route, auth = public, effect = mutating)]
#[derive(Clone, Debug, Deserialize)]
pub struct CtxParams;

pub async fn ctx_route(mut ctx: Ctx<CtxParams>) -> RouteResult<Response> {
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

/// Leitura de valores repetidos de query.
#[crate::route(GET, "/queries", "queries.route", handler = queries_route, auth = public)]
#[derive(Clone, Debug, Deserialize)]
pub struct QueriesParams;

pub async fn queries_route(ctx: Ctx<QueriesParams>) -> RouteResult<Response> {
    let tags = ctx.queries::<String>("tags")?;
    let nums = ctx.queries::<u64>("nums")?;
    Ok(format!("{tags:?}|{nums:?}").into_response())
}

pub fn queries_app() -> App {
    Routes::new(()).mount(queries_route).finish().expect("app")
}

/// Primeira rota para exercício de middleware.
#[crate::route(GET, "/mw-one", "mw.one", handler = mw_one, auth = public)]
#[derive(Clone, Debug, Deserialize)]
pub struct MwOneParams;

/// Segunda rota para exercício de middleware.
#[crate::route(GET, "/mw-two", "mw.two", handler = mw_two, auth = public)]
#[derive(Clone, Debug, Deserialize)]
pub struct MwTwoParams;

pub fn add_header(name: &'static str) -> impl Fn(&mut Request) -> BoxedMiddlewareFuture<'_> {
    move |request| {
        Box::pin(async move {
            request
                .headers_mut()
                .insert(name, HeaderValue::from_static("1"));
            Ok(())
        })
    }
}

pub fn global_mw(request: &mut Request) -> BoxedMiddlewareFuture<'_> {
    add_header("x-global")(request)
}

pub fn pending_mw(request: &mut Request) -> BoxedMiddlewareFuture<'_> {
    add_header("x-pending")(request)
}

pub fn deny_mw(_request: &mut Request) -> BoxedMiddlewareFuture<'_> {
    Box::pin(async move { Err(RouteError::Forbidden) })
}

pub fn seen<R: RouteSpec>(ctx: &Ctx<R>) -> String {
    let value = |name: &str| {
        ctx.headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("none")
    };
    format!("{}:{}", value("x-global"), value("x-pending"))
}

pub async fn mw_one(ctx: Ctx<MwOneParams>) -> RouteResult<Response> {
    Ok(seen(&ctx).into_response())
}

pub async fn mw_two(ctx: Ctx<MwTwoParams>) -> RouteResult<Response> {
    Ok(seen(&ctx).into_response())
}

pub async fn body_text(response: Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    String::from_utf8(bytes.to_vec()).expect("utf8")
}

pub struct CrossOrigin;

impl Sealed for CrossOrigin {}

impl RouteSpec for CrossOrigin {
    const OP: OperationId = OperationId::from_static("cross_origin");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const ORIGINS: OriginPolicy =
        OriginPolicy::new(&["https://api.example"]).with_allowed_headers(&["content-type"]);
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub struct CrossOriginRich;

impl Sealed for CrossOriginRich {}

impl RouteSpec for CrossOriginRich {
    const OP: OperationId = OperationId::from_static("cross_origin_rich");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"])
        .with_credentials()
        .with_readable_headers(&["x-request-id"]);
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub struct FormRoute;

impl Sealed for FormRoute {}

impl RouteSpec for FormRoute {
    const OP: OperationId = OperationId::from_static("form_item");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const FORM_METHOD: crate::contract::FormMethod = crate::contract::FormMethod::PUT_PATCH_DELETE;
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn echo_method(_params: ItemParams, method: Method) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(method.as_str().to_owned()))
        .expect("response")
}

#[derive(Clone, Debug, Deserialize)]
pub struct TeapotParams;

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

pub struct TeapotRoute;

impl Sealed for TeapotRoute {}

impl RouteSpec for TeapotRoute {
    const OP: OperationId = OperationId::from_static("teapot");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const CACHE: CachePlan = CachePlan::NO_STORE;
    type Params = TeapotParams;
    type Body = ();
    type Query = ();
    type Output = crate::teapot::Teapot;
}

pub async fn teapot_handler(_params: TeapotParams) -> http::Response<crate::contract::BytesBody> {
    crate::contract::Project::project(crate::teapot::Teapot)
}

pub struct FixedNonce;

impl NonceSource for FixedNonce {
    fn nonce(&self) -> Result<Arc<str>, RouteError> {
        Ok(Arc::from("test-nonce"))
    }
}

pub struct PreloadRoute;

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
    type Query = ();
    type Output = http::Response<Body>;
}

pub struct VersionedPreloadRoute;

impl Sealed for VersionedPreloadRoute {}

impl RouteSpec for VersionedPreloadRoute {
    const OP: OperationId = OperationId::from_static("versioned_preload_page");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const PRELOAD: &'static [&'static str] = &["/assets/app.js?v=abcd1234abcd"];
    const CONTENT_TYPE: &'static str = "text/html; charset=utf-8";
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn html_page(_params: ItemParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Body::from("<p>ok</p>"))
        .expect("response")
}

pub struct SpeculationRoute;

impl Sealed for SpeculationRoute {}

impl RouteSpec for SpeculationRoute {
    const OP: OperationId = OperationId::from_static("speculation_page");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const SPECULATION_RULES: Option<&'static str> = Some("/assets/rules.json");
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub struct DenyAuth;

impl Authorizer for DenyAuth {
    fn authorize(&self, _context: &AuthContext<'_>) -> Result<(), RouteError> {
        Err(RouteError::Unauthenticated)
    }
}

pub struct SecureGet;

impl Sealed for SecureGet {}

impl RouteSpec for SecureGet {
    const OP: OperationId = OperationId::from_static("secure_get");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub struct DenyLimit;

impl RateLimiter for DenyLimit {
    fn check(&self, _key: &RateKey<'_>, _policy: RateLimitPolicy) -> Result<(), RouteError> {
        Err(RouteError::LimitExceeded {
            limit: "rate",
            retry_after: None,
        })
    }
}

pub async fn request(app: &App, builder: http::request::Builder) -> Response {
    request_with(app, builder.body(Body::empty()).expect("request")).await
}

pub async fn request_with(app: &App, request: Request) -> Response {
    let mut service = app.clone();
    service.call(request).await.expect("response")
}
