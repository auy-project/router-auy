//! Integração de autorização assíncrona, grant opaco, efeito e cookies de auth.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::*;
use crate::authority::{
    AuthContext, AuthMechanism, Authorization, AuthorizerFuture, ConfirmationFuture,
    ConfirmationLedger, EffectDecision, EffectRequest,
};
use crate::contract::{
    AuthRequirement, CookiePolicy, EffectClass, OperationId, OriginPolicy, RouteSpec,
    sealed::Sealed,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct IdentityCtx {
    subject: &'static str,
}

struct BearerAuth;

impl Authorizer for BearerAuth {
    fn decide<'a>(&'a self, _context: &'a AuthContext<'_>) -> AuthorizerFuture<'a> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            Ok(Authorization::bearer().with_context(IdentityCtx { subject: "alice" }))
        })
    }
}

struct BearerAction;

impl Sealed for BearerAction {}

impl RouteSpec for BearerAction {
    const OP: OperationId = OperationId::from_static("auth.bearer_action");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]);
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

async fn bearer_action(ctx: Ctx<BearerAction>) -> RouteResult<Response> {
    let Some(grant) = ctx.authorization() else {
        return Err(RouteError::Unauthenticated);
    };
    if grant.mechanism() != AuthMechanism::Bearer {
        return Err(RouteError::Forbidden);
    }
    let Some(identity) = grant.context::<IdentityCtx>() else {
        return Err(RouteError::Forbidden);
    };
    Ok(Response::builder()
        .status(StatusCode::OK)
        .body(Body::from(identity.subject))
        .expect("response"))
}

#[tokio::test]
async fn async_bearer_grant_skips_csrf_and_reaches_handler_with_context() {
    let app = Routes::new(())
        .with_authorizer(Arc::new(BearerAuth))
        .with_auth_challenge("Bearer realm=\"api\"")
        .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
        .with_canonical_origin("https://api.example")
        .mount_raw::<BearerAction, _, _>(bearer_action)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "alice");
}

struct StepUpAuth;

impl Authorizer for StepUpAuth {
    fn decide<'a>(&'a self, _context: &'a AuthContext<'_>) -> AuthorizerFuture<'a> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            Err(RouteError::StepUpRequired)
        })
    }
}

#[tokio::test]
async fn step_up_decision_has_stable_error_code_and_never_reaches_handler() {
    let app = Routes::new(())
        .with_authorizer(Arc::new(StepUpAuth))
        .with_auth_challenge("Bearer realm=\"api\"")
        .with_canonical_origin("https://example.com")
        .mount_raw::<SecureGet, _, _>(show_item)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .uri("/items/1")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = body_text(response).await;
    assert!(body.contains("auth.step_up_required"), "{body}");
}

struct RecordingLedger {
    seen: Arc<AtomicBool>,
}

impl ConfirmationLedger for RecordingLedger {
    fn decide_async<'a>(&'a self, request: &'a EffectRequest<'a>) -> ConfirmationFuture<'a> {
        let seen = Arc::clone(&self.seen);
        let valid = request.effect == EffectClass::Consequential
            && request
                .grant
                .and_then(|grant| grant.context::<IdentityCtx>())
                .is_some_and(|identity| identity.subject == "alice")
            && request.headers.contains_key("x-confirmation-id");
        Box::pin(async move {
            tokio::task::yield_now().await;
            seen.store(valid, Ordering::SeqCst);
            if valid {
                Ok(EffectDecision::Confirmed)
            } else {
                Err(RouteError::Forbidden)
            }
        })
    }
}

struct ConfirmedAction;

impl Sealed for ConfirmedAction {}

impl RouteSpec for ConfirmedAction {
    const OP: OperationId = OperationId::from_static("auth.confirmed_action");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::Consequential;
    const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]);
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

async fn confirmed_action(_ctx: Ctx<ConfirmedAction>) -> RouteResult<Response> {
    Ok(Response::builder()
        .status(StatusCode::OK)
        .body(Body::from("confirmed"))
        .expect("response"))
}

#[tokio::test]
async fn async_effect_ledger_receives_effect_and_verified_grant() {
    let seen = Arc::new(AtomicBool::new(false));
    let app = Routes::new(())
        .with_authorizer(Arc::new(BearerAuth))
        .with_auth_challenge("Bearer realm=\"api\"")
        .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
        .with_confirmation(Arc::new(RecordingLedger {
            seen: Arc::clone(&seen),
        }))
        .with_canonical_origin("https://api.example")
        .mount_raw::<ConfirmedAction, _, _>(confirmed_action)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header("x-confirmation-id", "confirm-1")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(seen.load(Ordering::SeqCst));
}

struct FormMutate;

impl Sealed for FormMutate {}

impl RouteSpec for FormMutate {
    const OP: OperationId = OperationId::from_static("auth.form_mutate");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]);
    const COOKIE: CookiePolicy = CookiePolicy::session("__Host-session");
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

async fn form_handler(_params: ItemParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .body(Body::empty())
        .expect("response")
}

fn form_app(csrf: CsrfConfig) -> App {
    Routes::new(())
        .with_csrf(csrf)
        .with_canonical_origin("https://api.example")
        .mount_raw::<FormMutate, _, _>(form_handler)
        .finish()
        .expect("app")
}

fn token_for_form(csrf: &CsrfConfig) -> String {
    csrf.token("session-1").expect("token")
}

#[tokio::test]
async fn csrf_accepts_urlencoded_and_multipart_form_token() {
    let csrf = CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session").with_field("_token");
    let token = token_for_form(&csrf);
    let app = form_app(csrf);
    let cookie = format!("__Host-session=session-1; __Host-csrf={token}");
    let encoded = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://api.example")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(format!("_token={token}&x=1")))
            .expect("request"),
    )
    .await;
    assert_eq!(encoded.status(), StatusCode::OK);

    let multipart_body = format!(
        "--b\r\nContent-Disposition: form-data; name=\"_token\"\r\n\r\n{token}\r\n--b--\r\n"
    );
    let multipart = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://api.example")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "multipart/form-data; boundary=b")
            .body(Body::from(multipart_body))
            .expect("request"),
    )
    .await;
    assert_eq!(multipart.status(), StatusCode::OK);
}

#[tokio::test]
async fn csrf_rejects_form_without_token() {
    let csrf = CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session");
    let app = form_app(csrf);
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://api.example")
            .header(
                header::COOKIE,
                "__Host-session=session-1; __Host-csrf=missing",
            )
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("x=1"))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[crate::route(
    GET,
    "/auth-cookies",
    "auth.cookies",
    handler = cookie_handler,
    auth = public,
    cache = no_store,
    cookies = [
        session("__Host-session"),
        session("__Host-csrf"),
        transient("__Host-state", 120)
    ]
)]
#[derive(Clone, Debug, Deserialize)]
struct CookieParams;

async fn cookie_handler(_ctx: Ctx<CookieParams>) -> RouteResult {
    let mut response = Response::builder()
        .status(StatusCode::OK)
        .body(Body::empty())
        .expect("response");
    let headers = response.headers_mut();
    headers.append(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "__Host-session=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
        ),
    );
    headers.append(
        header::SET_COOKIE,
        HeaderValue::from_static("__Host-csrf=abc; Path=/; Secure; HttpOnly; SameSite=Lax"),
    );
    headers.append(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "__Host-state=xyz; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=60",
        ),
    );
    Ok(response)
}

#[tokio::test]
async fn multiple_and_transient_cookies_are_validated_and_deletion_is_allowed() {
    let app = Routes::new(())
        .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
        .mount(cookie_handler)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .uri("/auth-cookies")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    let status = response.status();
    let body = body_text(response).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

struct BadTransientCookie;

impl Sealed for BadTransientCookie {}

impl RouteSpec for BadTransientCookie {
    const OP: OperationId = OperationId::from_static("auth.bad_transient");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const COOKIES: &'static [CookiePolicy] = &[CookiePolicy::transient(
        "__Host-state",
        Duration::from_secs(60),
    )];
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

async fn bad_transient_handler(_params: ItemParams) -> http::Response<Body> {
    http::Response::builder()
        .status(StatusCode::OK)
        .header(
            header::SET_COOKIE,
            "__Host-state=xyz; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=120",
        )
        .body(Body::empty())
        .expect("response")
}

#[tokio::test]
async fn transient_cookie_beyond_declared_prazo_is_rejected() {
    let app = Routes::new(())
        .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
        .mount_raw::<BadTransientCookie, _, _>(bad_transient_handler)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .uri("/items/1")
            .body(Body::empty())
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

struct DuplicateCookie;

impl Sealed for DuplicateCookie {}

impl RouteSpec for DuplicateCookie {
    const OP: OperationId = OperationId::from_static("auth.duplicate_cookie");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const COOKIE: CookiePolicy = CookiePolicy::session("__Host-session");
    const COOKIES: &'static [CookiePolicy] = &[CookiePolicy::session("__Host-session")];
    type Params = ItemParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<Body>;
}

#[tokio::test]
async fn duplicate_cookie_declarations_are_rejected_at_boot() {
    let result = Routes::new(())
        .mount_raw::<DuplicateCookie, _, _>(show_item)
        .finish();
    assert!(matches!(result, Err(RouteError::PolicyMismatch { .. })));
}
