// invariant: route.registry.compile_time_dedupe
// expected: scope! recusa método+path duplicados antes do boot
use router_auy::prelude::*;

#[route(GET, "/dup", "dup.one", handler = one, auth = public)]
#[derive(Deserialize)]
struct One;

async fn one(_: Ctx<One>) -> RouteResult {
    Ok(axum::response::Response::new(axum::body::Body::empty()))
}

#[route(GET, "/dup", "dup.two", handler = two, auth = public)]
#[derive(Deserialize)]
struct Two;

async fn two(_: Ctx<Two>) -> RouteResult {
    Ok(axum::response::Response::new(axum::body::Body::empty()))
}

fn main() {
    let _ = scope! { state: (), routes: [One, Two] };
}
