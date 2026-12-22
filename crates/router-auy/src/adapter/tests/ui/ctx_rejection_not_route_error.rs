// invariant: route.ctx.rejection
// expected: Ctx<R> exige que a rejeição de R::Params converta em RouteError

use axum::extract::FromRequestParts;
use http::Method;
use router_auy::adapter::Ctx;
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

impl<S> FromRequestParts<S> for Params
where
    S: Send + Sync,
{
    type Rejection = http::StatusCode;

    fn from_request_parts(
        _parts: &mut http::request::Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> {
        std::future::ready(Ok(Self))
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
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

fn assert_extractor<T: axum::extract::FromRequest<()>>() {}

fn main() {
    assert_extractor::<Ctx<Spec>>();
}
