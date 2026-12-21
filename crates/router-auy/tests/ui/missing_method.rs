// invariant: route.spec.method_required
// expected: METHOD é item obrigatório de RouteSpec; sem ele o impl falha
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
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = Params;
    type Query = ();
    type Body = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

fn main() {
    let _ = Method::GET;
}
