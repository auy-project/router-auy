// invariant: route.spec.sealed
// expected: RouteSpec exige Params selado; impl manual sem Sealed falha
use http::Method;
use router_auy::contract::{AuthRequirement, EffectClass, OperationId, PathParams, RouteSpec};

#[derive(serde::Deserialize)]
struct Params;

impl PathParams for Params {
    const PATH: &'static str = "/a";

    fn to_uri(&self) -> http::Uri {
        http::Uri::from_static("/a")
    }
}

impl RouteSpec for Params {
    const OP: OperationId = OperationId::from_static("show");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = Params;
    type Query = ();
    type Body = ();
    type Output = router_auy::adapter::Response<router_auy::adapter::Body>;
}

fn main() {}
