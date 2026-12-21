// invariant: route.params.typed
// expected: Params precisa implementar PathParams; String é recusado
use http::Method;
use router_auy::contract::{
    AuthRequirement, EffectClass, OperationId, RouteSpec, sealed::Sealed,
};

struct Spec;

impl Sealed for Spec {}

impl RouteSpec for Spec {
    const OP: OperationId = OperationId::from_static("show");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = String;
    type Query = ();
    type Body = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

fn main() {}
