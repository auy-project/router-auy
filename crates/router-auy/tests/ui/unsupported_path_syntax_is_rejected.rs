// invariant: route.path.syntax_closed
// expected: macro recusa sintaxe que o matchit não pode representar
#[router_auy::route(GET, "/a/:id?", "bad.path", handler = bad, auth = public)]
#[derive(serde::Deserialize)]
struct Bad;

async fn bad(_: router_auy::Ctx<Bad>) -> router_auy::RouteResult {
    Ok(axum::response::Response::new(axum::body::Body::empty()))
}

fn main() {}
