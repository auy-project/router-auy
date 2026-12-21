//! Hardening v2: middleware global, paths qualificados, extensões e saída declarada.
#![cfg(feature = "axum-adapter")]
#![allow(
    clippy::expect_used,
    clippy::redundant_pub_crate,
    reason = "testes com fixtures deterministas e wrapper gerado visível ao módulo pai"
)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use router_auy::contract::Project;
use router_auy::prelude::*;
use tower::ServiceExt as _;

static GLOBAL_CALLS: AtomicU64 = AtomicU64::new(0);
static ROUTE_CALLS: AtomicU64 = AtomicU64::new(0);

#[middleware]
async fn global_mark(_request: &mut Request) -> Result<(), RouteError> {
    std::future::ready(()).await;
    GLOBAL_CALLS.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

#[middleware]
async fn route_mark(_request: &mut Request) -> Result<(), RouteError> {
    std::future::ready(()).await;
    ROUTE_CALLS.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

#[route(GET, "/global", "hardening.global", handler = global_handler, auth = public, middleware = [route_mark])]
#[derive(Deserialize)]
struct Global;

async fn global_handler(_: Ctx<Global>) -> RouteResult {
    Ok(Response::new(Body::empty()))
}

#[app(middleware = [global_mark])]
fn global_app() -> Result<App, RouteError> {
    scope! { state: (), routes: [Global] }
}

#[tokio::test]
async fn app_global_middleware_runs_once() {
    GLOBAL_CALLS.store(0, Ordering::SeqCst);
    ROUTE_CALLS.store(0, Ordering::SeqCst);
    let app = global_app().expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/global")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(GLOBAL_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(ROUTE_CALLS.load(Ordering::SeqCst), 1);
}

mod auth {
    use axum::extract::Request;
    use router_auy::prelude::*;

    #[middleware]
    pub(super) async fn check(_request: &mut Request) -> Result<(), RouteError> {
        std::future::ready(()).await;
        Ok(())
    }
}

#[route(GET, "/qualified", "hardening.qualified", handler = qualified, auth = public, middleware = [auth::check])]
#[derive(Deserialize)]
struct Qualified;

async fn qualified(_: Ctx<Qualified>) -> RouteResult {
    Ok(Response::new(Body::empty()))
}

#[tokio::test]
async fn qualified_middleware_path_resolves() {
    let app = scope! { state: (), routes: [Qualified] }
        .finish()
        .expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/qualified")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
}

#[derive(Clone, Copy)]
struct Marker(u64);

#[middleware]
async fn mark(request: &mut Request) -> Result<(), RouteError> {
    std::future::ready(()).await;
    request.extensions_mut().insert(Marker(7));
    Ok(())
}

#[route(GET, "/extension", "hardening.extension", handler = extension, auth = public, middleware = [mark])]
#[derive(Deserialize)]
struct ExtensionRoute;

async fn extension(ctx: Ctx<ExtensionRoute>) -> RouteResult {
    let value = ctx.extension::<Marker>().map_or(0, |marker| marker.0);
    Ok(value.to_string().into_response())
}

#[tokio::test]
async fn ctx_reads_middleware_extension() {
    let app = scope! { state: (), routes: [ExtensionRoute] }
        .finish()
        .expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/extension")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    assert_eq!(body.as_ref(), b"7");
}

struct ItemView {
    value: String,
}

impl Project for ItemView {
    type Body = Body;

    fn project(self) -> Response {
        Response::new(Body::from(self.value))
    }
}

#[route(GET, "/view", "hardening.view", handler = view, auth = public, output = ItemView)]
#[derive(Deserialize)]
struct View;

async fn view(_: Ctx<View>) -> RouteResult<ItemView> {
    std::future::ready(()).await;
    Ok(ItemView {
        value: "view".to_owned(),
    })
}

#[tokio::test]
async fn declared_output_is_projected() {
    let app = scope! { state: (), routes: [View] }.finish().expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/view")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    assert_eq!(body.as_ref(), b"view");
}

static HANDLER_CALLED: AtomicBool = AtomicBool::new(false);

#[derive(serde::Deserialize)]
struct Payload {
    value: u64,
}

#[route(POST, "/declared", "hardening.declared", handler = declared, auth = public, effect = mutating, body = Payload)]
#[derive(Deserialize)]
struct Declared;

async fn declared(ctx: Ctx<Declared>) -> RouteResult {
    HANDLER_CALLED.store(true, Ordering::SeqCst);
    let value = ctx.decoded_body().map_or(0, |payload| payload.value);
    Ok(value.to_string().into_response())
}

#[tokio::test]
async fn declared_body_query_are_validated_before_handler() {
    HANDLER_CALLED.store(false, Ordering::SeqCst);
    let build = || {
        scope! {
            state: (),
            with: [with_canonical_origin("https://example.com")],
            routes: [Declared],
        }
        .finish()
        .expect("app")
    };

    let invalid = build()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/declared")
                .header("origin", "https://example.com")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"value":"nope"}"#))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert!(!HANDLER_CALLED.load(Ordering::SeqCst));

    let valid = build()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/declared")
                .header("origin", "https://example.com")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"value":42}"#))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(valid.status(), StatusCode::OK);
    assert!(HANDLER_CALLED.load(Ordering::SeqCst));
    let body = axum::body::to_bytes(valid.into_body(), usize::MAX)
        .await
        .expect("body");
    assert_eq!(body.as_ref(), b"42");
}
