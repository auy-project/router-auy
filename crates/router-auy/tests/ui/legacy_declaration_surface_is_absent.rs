// invariant: route.surface.attribute_only
// expected: macro_rules antigo não existe mais na superfície
fn main() {
    router_auy::get_route!(
        #[derive(serde::Deserialize)]
        Search,
        "/busca",
        "site.search"
    );
}
