//! Superfície v2: atributos, defaults fechados, `:id`, query repetida e middleware.
#![cfg(feature = "axum-adapter")]
#![allow(
    clippy::expect_used,
    reason = "testes com fixtures deterministas e valores conhecidos"
)]

use std::sync::atomic::{AtomicBool, Ordering};

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::ORIGIN;
use axum::response::IntoResponse;
use router_auy::contract::{AuthRequirement, CachePlan, EffectClass, PathParams, RouteSpec};
use router_auy::prelude::*;
use tower::ServiceExt as _;

#[route(GET, "/busca", "site.search", handler = search, auth = public)]
#[derive(Deserialize)]
struct Search;

async fn search(_: Ctx<Search>) -> RouteResult {
    Ok(axum::response::Response::new(Body::empty()))
}

#[tokio::test]
async fn app_serves_the_declared_route() {
    let app = app().expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/busca")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
}
#[app]
fn app() -> Result<App, RouteError> {
    scope! { state: (), routes: [Search] }
}

#[route(GET, "/closed", "test.closed", handler = closed)]
#[derive(Deserialize)]
struct Closed;

async fn closed(_: Ctx<Closed>) -> RouteResult {
    Ok(axum::response::Response::new(Body::empty()))
}

#[route(POST, "/mutate", "test.mutate", handler = mutate)]
#[derive(Deserialize)]
struct Mutate;

async fn mutate(_: Ctx<Mutate>) -> RouteResult {
    Ok(axum::response::Response::new(Body::empty()))
}

#[test]
fn safe_defaults_are_closed() {
    assert_eq!(Closed::AUTH, AuthRequirement::Authenticated);
    assert_eq!(Closed::EFFECT, EffectClass::ReadOnly);
    assert_eq!(Closed::CACHE, CachePlan::PRIVATE);
    assert_eq!(Mutate::AUTH, AuthRequirement::Authenticated);
    assert_eq!(Mutate::EFFECT, EffectClass::Mutating);
    assert_eq!(Mutate::CACHE, CachePlan::PRIVATE);
}

#[route(GET, "/entry/:id/comment/:commentId", "comment.show", handler = show, auth = public)]
#[derive(Deserialize)]
struct Comment {
    id: u64,
    comment_id: u64,
}

async fn show(_: Ctx<Comment>) -> RouteResult {
    Ok(axum::response::Response::new(Body::empty()))
}
#[test]
fn colon_capture_becomes_matchit_path() {
    assert_eq!(Comment::PATH, "/entry/{id}/comment/{commentId}");
    let comment = Comment {
        id: 7,
        comment_id: 9,
    };
    assert_eq!(comment.to_uri(), "/entry/7/comment/9");
}

#[route(GET, "/queries", "queries.repeat", handler = repeat, auth = public)]
#[derive(Deserialize)]
struct Repeat;

async fn repeat(ctx: Ctx<Repeat>) -> RouteResult {
    let tags = ctx.queries::<String>("tags")?;
    Ok(format!("{tags:?}").into_response())
}

#[tokio::test]
async fn queries_keep_repeated_values() {
    let app = scope! { state: (), routes: [Repeat] }
        .finish()
        .expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/queries?tags=A&tags=B")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    assert_eq!(body.as_ref(), br#"["A", "B"]"#);
}

static MIDDLEWARE_RAN: AtomicBool = AtomicBool::new(false);
static HANDLER_RAN: AtomicBool = AtomicBool::new(false);

#[middleware]
async fn mark(request: &mut Request) -> Result<(), RouteError> {
    std::future::ready(()).await;
    MIDDLEWARE_RAN.store(true, Ordering::SeqCst);
    request.extensions_mut().insert(Mark);
    Ok(())
}

#[derive(Clone, Copy)]
struct Mark;

#[route(GET, "/guarded", "test.guarded", handler = guarded, auth = public, middleware = [mark])]
#[derive(Deserialize)]
struct Guarded;

async fn guarded(_: Ctx<Guarded>) -> RouteResult {
    HANDLER_RAN.store(true, Ordering::SeqCst);
    Ok(axum::response::Response::new(Body::empty()))
}

#[tokio::test]
async fn middleware_runs_after_authority_and_before_handler() {
    MIDDLEWARE_RAN.store(false, Ordering::SeqCst);
    HANDLER_RAN.store(false, Ordering::SeqCst);
    let app = scope! {
        state: (),
        with: [with_canonical_origin("https://example.com")],
        routes: [Guarded],
    }
    .finish()
    .expect("app");

    let rejected = app
        .oneshot(
            Request::builder()
                .uri("/guarded")
                .header(ORIGIN, "https://evil.example")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_ne!(rejected.status(), StatusCode::OK);
    assert!(!MIDDLEWARE_RAN.load(Ordering::SeqCst));
    assert!(!HANDLER_RAN.load(Ordering::SeqCst));

    let app = scope! {
        state: (),
        with: [with_canonical_origin("https://example.com")],
        routes: [Guarded],
    }
    .finish()
    .expect("app");
    let accepted = app
        .oneshot(
            Request::builder()
                .uri("/guarded")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(accepted.status(), StatusCode::OK);
    assert!(MIDDLEWARE_RAN.load(Ordering::SeqCst));
    assert!(HANDLER_RAN.load(Ordering::SeqCst));
}
