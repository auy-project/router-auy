// invariant: route.spec.cross_fields
// expected: compila com Params tipado, METHOD declarado, Output projetável e política explícita
use router_auy::prelude::*;

#[route(GET, "/busca", "site.search", handler = search, auth = public)]
#[derive(serde::Deserialize)]
struct Search;

async fn search(_: Ctx<Search>) -> RouteResult {
    Ok(axum::response::Response::new(axum::body::Body::empty()))
}

#[route(POST, "/lab", "lab.form", handler = form, auth = public, effect = mutating)]
#[derive(serde::Deserialize)]
struct Form;

async fn form(_: Ctx<Form>) -> RouteResult {
    Ok(axum::response::Response::new(axum::body::Body::empty()))
}

fn main() {
    let _ = Routes::new(());
    let _ = router_auy::link::link::<Search>(&Search);
}
