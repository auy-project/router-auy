//! Exemplo mínimo do roteador tipado.
use router_auy::prelude::*;

#[route(GET, "/busca", "site.search", auth = public)]
#[derive(Deserialize)]
struct Search;

#[rustfmt::skip]
async fn search(_: Ctx<Search>) -> RouteResult { Ok(axum::response::Response::new(axum::body::Body::empty())) }

#[app]
fn app() -> Result<App, RouteError> {
    scope! { state: (), routes: [Search] }
}

#[rustfmt::skip]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> { let l = tokio::net::TcpListener::bind("127.0.0.1:0").await?; app()?.serve(l).await?; Ok(()) }
