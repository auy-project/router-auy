//! Prova de ponta a ponta: origem e CSRF são checados antes do handler.
#![cfg(feature = "axum-adapter")]

use axum::body::Body;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use http::{Method, StatusCode, Uri, header};
use router_auy::adapter::Routes;
use router_auy::authority::CsrfConfig;
use router_auy::contract::{
    AuthRequirement, Budget, CachePlan, CookiePolicy, EffectClass, OperationId, OriginPolicy,
    PathParams, RouteSpec, sealed::Sealed,
};
use serde::Deserialize;
use tower::ServiceExt as _;

const ALLOWED: &[&str] = &["https://example.com"];

#[derive(Clone, Debug, Deserialize)]
struct ItemParams {
    id: String,
}

impl<S> FromRequestParts<S> for ItemParams
where
    S: Send + Sync,
{
    type Rejection = std::convert::Infallible;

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
    const OP: OperationId = OperationId::from_static("mutate_item");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const CACHE: CachePlan = CachePlan::NO_STORE;
    const ORIGINS: OriginPolicy = OriginPolicy::new(ALLOWED);
    const BUDGET: Budget = Budget::DEFAULT;
    const COOKIE: CookiePolicy = CookiePolicy::session("__Host-session");
    const CONTENT_TYPE: &'static str = "application/json";

    type Params = Self;
    type Body = ();
    type Output = http::Response<Body>;
}

async fn mutate(_params: ItemParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .body(Body::from("ok"))
        .expect("response")
}

fn app() -> router_auy::adapter::App {
    Routes::new()
        .with_csrf(CsrfConfig::new(
            b"0123456789abcdef0123456789abcdef".to_vec(),
            "__Host-session",
        ))
        .mount::<ItemParams, _, _>(mutate)
        .finish()
        .expect("app")
}

fn request(origin: &str, token: Option<&str>) -> http::Request<Body> {
    let cookie = token.map_or_else(
        || "__Host-session=session-1".to_owned(),
        |token| format!("__Host-session=session-1; __Host-csrf={token}"),
    );
    let mut builder = http::Request::builder()
        .method(Method::POST)
        .uri("/items/1")
        .header(header::ORIGIN, origin)
        .header(header::COOKIE, cookie);
    if let Some(token) = token {
        builder = builder.header("x-csrf-token", token);
    }
    builder.body(Body::empty()).expect("request")
}

#[tokio::test]
async fn cross_origin_is_rejected_before_effect() {
    let response = app()
        .router()
        .oneshot(request("https://evil.example", Some("token")))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn missing_csrf_token_is_rejected() {
    let response = app()
        .router()
        .oneshot(request("https://example.com", None))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn valid_origin_and_token_reach_the_handler() {
    let csrf = CsrfConfig::new(
        b"0123456789abcdef0123456789abcdef".to_vec(),
        "__Host-session",
    );
    let token = csrf.token("session-1").expect("token");
    let response = app()
        .router()
        .oneshot(request("https://example.com", Some(&token)))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
}
