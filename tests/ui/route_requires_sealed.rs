use router_auy::contract::PathParams;

#[derive(serde::Deserialize)]
struct Params;

impl PathParams for Params {
    const PATH: &'static str = "/a";

    fn to_uri(&self) -> http::Uri {
        http::Uri::from_static("/a")
    }
}

router_auy::route!(Params, "show");
fn main() {}
