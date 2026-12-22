//! CSRF e `Sec-Fetch-Site` seguem o `AuthMechanism` verificado e a capability declarada.

use std::sync::Arc;

use super::*;
use crate::authority::{AuthContext, Authorization, Authorizer, AuthorizerFuture};
use crate::contract::{
    AuthRequirement, CookiePolicy, CsrfRoute, EffectClass, OperationId, OriginPolicy, RouteSpec,
    sealed::Sealed,
};

struct SessionAuth;

impl Authorizer for SessionAuth {
    fn decide<'a>(&'a self, _context: &'a AuthContext<'_>) -> AuthorizerFuture<'a> {
        Box::pin(async { Ok(Authorization::session()) })
    }
}

struct BearerAuth;

impl Authorizer for BearerAuth {
    fn decide<'a>(&'a self, _context: &'a AuthContext<'_>) -> AuthorizerFuture<'a> {
        Box::pin(async { Ok(Authorization::bearer()) })
    }
}

struct SessionCrossSite;

impl Sealed for SessionCrossSite {}

impl RouteSpec for SessionCrossSite {
    const OP: OperationId = OperationId::from_static("auth.session_cross_site");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const COOKIE: CookiePolicy = CookiePolicy::session("__Host-session");
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

async fn session_cross_site(_ctx: Ctx<SessionCrossSite>) -> RouteResult<Response> {
    Ok(ok_response("session"))
}

struct BearerCrossSite;

impl Sealed for BearerCrossSite {}

impl RouteSpec for BearerCrossSite {
    const OP: OperationId = OperationId::from_static("auth.bearer_cross_site");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const ORIGINS: OriginPolicy = OriginPolicy::SAME_ORIGIN;
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

async fn bearer_cross_site(_ctx: Ctx<BearerCrossSite>) -> RouteResult<Response> {
    Ok(ok_response("bearer"))
}

struct CapabilityCrossSite;

impl Sealed for CapabilityCrossSite {}

impl RouteSpec for CapabilityCrossSite {
    const OP: OperationId = OperationId::from_static("auth.capability_cross_site");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const ORIGINS: OriginPolicy = OriginPolicy::SAME_ORIGIN;
    const CSRF: CsrfRoute = CsrfRoute::Capability("upload assinado");
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

async fn capability_cross_site(_ctx: Ctx<CapabilityCrossSite>) -> RouteResult<Response> {
    Ok(ok_response("capability"))
}

struct StatelessCrossSite;

impl Sealed for StatelessCrossSite {}

impl RouteSpec for StatelessCrossSite {
    const OP: OperationId = OperationId::from_static("auth.stateless_cross_site");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const ORIGINS: OriginPolicy = OriginPolicy::SAME_ORIGIN;
    const CSRF: CsrfRoute = CsrfRoute::Stateless("ticket anônimo");
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

async fn stateless_cross_site(_ctx: Ctx<StatelessCrossSite>) -> RouteResult<Response> {
    Ok(ok_response("stateless"))
}

fn ok_response(body: &'static str) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .body(Body::from(body))
        .expect("response")
}

#[tokio::test]
async fn cross_site_session_is_denied_after_authorization() {
    let csrf = CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session");
    let token = csrf.token("session-1").expect("token");
    let app = Routes::new(())
        .with_authorizer(Arc::new(SessionAuth))
        .with_auth_challenge("Bearer realm=\"api\"")
        .with_csrf(csrf)
        .with_canonical_origin("https://api.example")
        .mount_raw::<SessionCrossSite, _, _>(session_cross_site)
        .finish()
        .expect("app");
    let cookie = format!("__Host-session=session-1; __Host-csrf={token}");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header("sec-fetch-site", "cross-site")
            .header(header::COOKIE, cookie)
            .header("x-csrf-token", &token)
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = body_text(response).await;
    assert!(body.contains("origin.denied"), "{body}");
}

#[tokio::test]
async fn cross_site_bearer_grant_skips_fetch_site_and_csrf() {
    let app = Routes::new(())
        .with_authorizer(Arc::new(BearerAuth))
        .with_auth_challenge("Bearer realm=\"api\"")
        .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
        .with_canonical_origin("https://api.example")
        .mount_raw::<BearerCrossSite, _, _>(bearer_cross_site)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header("sec-fetch-site", "cross-site")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "bearer");
}

#[tokio::test]
async fn stateless_route_skips_csrf_without_session_and_still_checks_origin() {
    let app = Routes::new(())
        .with_canonical_origin("https://api.example")
        .mount_raw::<StatelessCrossSite, _, _>(stateless_cross_site)
        .finish()
        .expect("app");
    let allowed = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(allowed.status(), StatusCode::OK);
    assert_eq!(body_text(allowed).await, "stateless");

    let cross_site = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header("sec-fetch-site", "cross-site")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(cross_site.status(), StatusCode::FORBIDDEN);
    assert!(body_text(cross_site).await.contains("origin.denied"));

    let denied = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://evil.example")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    assert!(body_text(denied).await.contains("origin.denied"));
}

#[tokio::test]
async fn cross_site_capability_route_skips_fetch_site_and_csrf() {
    let app = Routes::new(())
        .with_canonical_origin("https://api.example")
        .mount_raw::<CapabilityCrossSite, _, _>(capability_cross_site)
        .finish()
        .expect("app");
    let allowed = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header("sec-fetch-site", "cross-site")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(allowed.status(), StatusCode::OK);
    assert_eq!(body_text(allowed).await, "capability");

    let denied = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header("sec-fetch-site", "cross-site")
            .header(header::ORIGIN, "https://evil.example")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let body = body_text(denied).await;
    assert!(body.contains("origin.denied"), "{body}");
}
