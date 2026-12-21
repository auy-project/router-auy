// invariant: route.output.projected
// expected: Output precisa implementar Project; String não é saída projetável
use http::Method;
use router_auy::contract::{
    AuthRequirement, EffectClass, OperationId, PathParams, RouteSpec, sealed::Sealed,
};

#[derive(serde::Deserialize)]
struct Params;

impl Sealed for Params {}

impl PathParams for Params {
    const PATH: &'static str = "/a";

    fn to_uri(&self) -> http::Uri {
        http::Uri::from_static("/a")
    }
}

struct Spec;

impl Sealed for Spec {}

impl RouteSpec for Spec {
    const OP: OperationId = OperationId::from_static("show");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = Params;
    type Query = ();
    type Body = ();
    type Output = String;
}

fn main() {}
