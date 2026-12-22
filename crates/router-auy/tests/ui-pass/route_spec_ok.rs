// invariant: route.spec.cross_fields
// expected: compila com Params tipado, METHOD declarado, Output projetável e política explícita
use router_auy::prelude::*;

#[route(GET, "/busca", "site.search", handler = search, auth = public)]
#[derive(Deserialize)]
struct Search;

async fn search(_: Ctx<Search>) -> RouteResult {
    Ok(response::empty())
}

#[route(POST, "/lab", "lab.form", handler = form, auth = public, effect = mutating)]
#[derive(Deserialize)]
struct Form;

async fn form(_: Ctx<Form>) -> RouteResult {
    Ok(response::empty())
}

fn main() {
    let _ = Routes::new(());
    let _ = router_auy::link::link::<Search>(&Search);
}
