// invariant: route.body.deserializable
// expected: Body precisa ser DeserializeOwned; Raw não deriva Deserialize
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

struct Raw;

struct Spec;

impl Sealed for Spec {}

impl RouteSpec for Spec {
    const OP: OperationId = OperationId::from_static("show");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    type Params = Params;
    type Query = ();
    type Body = Raw;
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

fn main() {}
