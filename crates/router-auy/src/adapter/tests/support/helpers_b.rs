#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::*;

pub async fn echo_method_mutate(params: ItemParams, method: Method) -> http::Response<Body> {
    echo_method(params, method).await
}

#[derive(Clone, Debug, Deserialize)]
pub struct PublicParams;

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
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn public_item(_params: PublicParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .body(Body::from("ok"))
        .expect("response")
}

#[derive(Clone, Debug, Deserialize)]
pub struct StreamingParams;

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
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn stream_one(_params: StreamingParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .body(Body::from("x"))
        .expect("response")
}

pub struct TestLedger(EffectDecision);

impl ConfirmationLedger for TestLedger {
    fn decide(&self, request: &EffectRequest<'_>) -> Result<EffectDecision, RouteError> {
        assert_eq!(request.operation, OperationId::from_static("consequential"));
        Ok(self.0.clone())
    }
}

pub struct Consequential;

impl Sealed for Consequential {}

impl RouteSpec for Consequential {
    const OP: OperationId = OperationId::from_static("consequential");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Consequential;
    const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://example.com"]);
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub async fn run_effect(decision: EffectDecision) -> (StatusCode, usize) {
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
    let app = Routes::new(())
        .with_confirmation(Arc::new(TestLedger(decision)))
        .mount_raw::<Consequential, _, _>(handler)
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

pub fn asset_manifest() -> BTreeMap<&'static str, crate::asset::Asset> {
    let mut manifest = BTreeMap::new();
    manifest.insert(
        "css/app.css",
        crate::asset::Asset::new("body{}", "text/css", None).expect("asset"),
    );
    manifest
}

pub fn asset_app() -> Routes {
    Routes::new(())
        .mount_raw::<StreamingParams, _, _>(stream_one)
        .assets("/assets", asset_manifest())
}

pub struct AllowAll;

impl Authorizer for AllowAll {
    fn authorize(&self, _context: &AuthContext<'_>) -> Result<(), RouteError> {
        Ok(())
    }
}

pub const CSRF_SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

pub struct SecureMutate;

impl Sealed for SecureMutate {}

impl RouteSpec for SecureMutate {
    const OP: OperationId = OperationId::from_static("secure_mutate");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]);
    const CSRF: crate::contract::CsrfRoute = crate::contract::CsrfRoute::Exempt("webhook assinado");
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub struct StrictMutate;

impl Sealed for StrictMutate {}

impl RouteSpec for StrictMutate {
    const OP: OperationId = OperationId::from_static("strict_mutate");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]);
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub fn mutate_request() -> Request {
    Request::builder()
        .method(Method::POST)
        .uri("/items/1")
        .header(header::ORIGIN, "https://api.example")
        .header(header::COOKIE, "__Host-session=session-1")
        .body(Body::empty())
        .expect("request")
}

pub fn has_origin_vary(response: &Response) -> bool {
    response
        .headers()
        .get_all(header::VARY)
        .iter()
        .any(|value| {
            value.to_str().is_ok_and(|text| {
                text.split(',')
                    .any(|item| item.trim().eq_ignore_ascii_case("Origin"))
            })
        })
}

#[derive(Clone, Debug, Deserialize)]
pub struct TimedParams;

impl<S> FromRequestParts<S> for TimedParams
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

impl PathParams for TimedParams {
    const PATH: &'static str = "/timed";

    fn to_uri(&self) -> Uri {
        Uri::from_static("/timed")
    }
}

impl Sealed for TimedParams {}

impl RouteSpec for TimedParams {
    const OP: OperationId = OperationId::from_static("timed");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const TIMEOUT: Option<std::time::Duration> = Some(std::time::Duration::from_millis(10));
    type Params = Self;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub fn slow_middleware(_request: &mut Request) -> BoxedMiddlewareFuture<'_> {
    Box::pin(async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        Ok(())
    })
}

pub async fn timed_handler(_params: TimedParams) -> http::Response<Body> {
    Response::new(Body::empty())
}

#[derive(Clone, Debug, Deserialize)]
pub struct BudgetParams;

impl<S> FromRequestParts<S> for BudgetParams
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

impl PathParams for BudgetParams {
    const PATH: &'static str = "/budget";

    fn to_uri(&self) -> Uri {
        Uri::from_static("/budget")
    }
}

impl Sealed for BudgetParams {}

impl RouteSpec for BudgetParams {
    const OP: OperationId = OperationId::from_static("budget");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const BUDGET: Budget = Budget {
        max_concurrent: 1,
        ..Budget::DEFAULT
    };
    type Params = Self;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

pub static ACTIVE_MIDDLEWARE: AtomicUsize = AtomicUsize::new(0);
pub static MAX_ACTIVE_MIDDLEWARE: AtomicUsize = AtomicUsize::new(0);

pub fn counting_middleware(_request: &mut Request) -> BoxedMiddlewareFuture<'_> {
    Box::pin(async {
        let active = ACTIVE_MIDDLEWARE.fetch_add(1, Ordering::SeqCst);
        MAX_ACTIVE_MIDDLEWARE.fetch_max(active.saturating_add(1), Ordering::SeqCst);
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        ACTIVE_MIDDLEWARE.fetch_sub(1, Ordering::SeqCst);
        Ok(())
    })
}

pub async fn budget_handler(_params: BudgetParams) -> http::Response<Body> {
    Response::new(Body::empty())
}

#[derive(Clone, Debug, Deserialize)]
pub struct PageQuery {
    pub page: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DecodedBody {
    pub name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DeclaredParams;

impl<S> FromRequestParts<S> for DeclaredParams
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

impl PathParams for DeclaredParams {
    const PATH: &'static str = "/declared";

    fn to_uri(&self) -> Uri {
        Uri::from_static("/declared")
    }
}

impl Sealed for DeclaredParams {}

#[derive(Clone)]
pub struct Marker(u32);

pub fn marker_middleware(request: &mut Request) -> BoxedMiddlewareFuture<'_> {
    request.extensions_mut().insert(Marker(9));
    Box::pin(std::future::ready(Ok(())))
}

impl RouteSpec for DeclaredParams {
    const OP: OperationId = OperationId::from_static("declared");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const BUDGET: Budget = Budget {
        body_bytes: 64,
        ..Budget::DEFAULT
    };
    const DECLARED_QUERY: bool = true;
    const DECLARED_BODY: bool = true;
    type Params = Self;
    type Query = PageQuery;
    type Body = DecodedBody;
    type Output = http::Response<Body>;
}

pub async fn declared_handler(ctx: Ctx<DeclaredParams>) -> RouteResult<Response> {
    let query = ctx.decoded_query().expect("query");
    let body = ctx.decoded_body().expect("body");
    let marker = ctx.extension::<Marker>().map_or(0, |marker| marker.0);
    Ok((
        StatusCode::OK,
        format!("{}:{}:{}", query.page, body.name, marker),
    )
        .into_response())
}

pub fn declared_app() -> App {
    let marker: ErasedMiddleware = marker_middleware;
    Routes::new(())
        .with_middleware([marker])
        .with_canonical_origin("https://example.com")
        .mount::<DeclaredParams, _, _>(declared_handler)
        .finish()
        .expect("app")
}

pub fn declared_request(body: &'static str, content_type: &'static str) -> Request {
    Request::builder()
        .method(Method::POST)
        .uri("/declared?page=7")
        .header(header::ORIGIN, "https://example.com")
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .expect("request")
}
