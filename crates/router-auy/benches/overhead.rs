#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::disallowed_methods,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stdout,
    reason = "instrumento de medição: relógio, casts de amostra e expect em setup"
)]

//! Custo por requisição do adaptador contra `axum` puro.
//!
//! Mede tempo por requisição (medianas intercaladas). Serve para A/B entre
//! edições: rodar antes e depois e comparar as mesmas três linhas. A contagem de
//! alocações vive no harness externo, porque este crate proíbe `unsafe`.
//!
//! ```text
//! cargo bench --bench overhead
//! ```

use std::hint::black_box;
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::routing::get;
use http::{Method, StatusCode, Uri};
use router_auy::adapter::{Ctx, RouteResult, Routes};
use router_auy::contract::{
    AuthRequirement, EffectClass, OperationId, PathParams, RouteSpec, sealed::Sealed,
};
use serde::Deserialize;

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
    const OP: OperationId = OperationId::from_static("show_item");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = Self;
    type Query = ();
    type Body = ();
    type Output = http::Response<axum::body::Body>;
}

async fn handler(_ctx: Ctx<ItemParams>) -> RouteResult {
    Ok(http::Response::builder()
        .status(StatusCode::OK)
        .body(axum::body::Body::empty())
        .expect("response"))
}

async fn plain() -> StatusCode {
    StatusCode::OK
}

async fn time<S>(service: &mut S, uri: &str, n: usize) -> Duration
where
    S: tower::Service<http::Request<axum::body::Body>, Response = axum::response::Response>,
    S::Error: std::fmt::Debug,
{
    let start = Instant::now();
    for _ in 0..n {
        let request = http::Request::builder()
            .uri(uri)
            .body(axum::body::Body::empty())
            .expect("request");
        black_box(service.call(request).await.expect("response"));
    }
    start.elapsed()
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(20_000);
    let app = Routes::new(()).mount(handler).finish().expect("app");
    let mut ours = app;
    let mut pure = Router::new().route("/items/{id}", get(plain));
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    runtime.block_on(async {
        time(&mut ours, "/items/1", 2_000).await;
        time(&mut pure, "/items/1", 2_000).await;
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for _ in 0..9 {
            a.push(time(&mut ours, "/items/1", n).await);
            b.push(time(&mut pure, "/items/1", n).await);
        }
        a.sort_unstable();
        b.sort_unstable();
        let median = |values: &[Duration]| values[values.len() / 2].as_nanos() as f64 / n as f64;
        let (a_med, b_med) = (median(&a), median(&b));
        println!(
            "router-auy  mediana {a_med:>7.0} ns/req  min {:>7.0}",
            a[0].as_nanos() as f64 / n as f64
        );
        println!(
            "axum puro   mediana {b_med:>7.0} ns/req  min {:>7.0}",
            b[0].as_nanos() as f64 / n as f64
        );
        println!(
            "overhead    {:>7.0} ns/req ({:.1}x)",
            a_med - b_med,
            a_med / b_med
        );
    });
}
