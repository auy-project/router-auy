// invariant: route.path.syntax_closed
// expected: macro recusa sintaxe que o matchit não pode representar
use router_auy::prelude::*;

#[router_auy::route(GET, "/a/:id?", "bad.path", handler = bad, auth = public)]
#[derive(Deserialize)]
struct Bad;

async fn bad(_: Ctx<Bad>) -> RouteResult {
    Ok(response::empty())
}

fn main() {}
