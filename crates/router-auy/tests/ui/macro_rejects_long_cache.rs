// invariant: asset.cache.immutable
// expected: #[route(cache = public(segundos, ...))] recusa prazo acima de 1 dia
use router_auy::prelude::*;

#[route(GET, "/longo", "lab.long_cache", handler = longo, auth = public, cache = public(90_000, "v1"))]
#[derive(Deserialize)]
struct Longo;

async fn longo(_: Ctx<Longo>) -> RouteResult {
    Ok(response::empty())
}

fn main() {}
