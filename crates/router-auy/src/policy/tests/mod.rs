//! Testes da política de resposta.
//!
//! Módulo filho de `headers` para preservar o acesso ao validador interno da
//! política; cada arquivo cobre uma única responsabilidade.

use std::time::Duration;

use http::header::{IF_MATCH, IF_NONE_MATCH, ORIGIN, VARY};
use http::{Method, Request, Response, Uri};

use super::*;
use crate::contract::{
    AuthRequirement, Conditional, Csp, ETag, EffectClass, OriginPolicy, PathParams, RouteSpec,
    sealed::Sealed,
};
use crate::policy::{RangeSpec, apply_range, evaluate_conditional, origin_allowed, parse_range};

#[derive(serde::Deserialize)]
struct Params;

impl PathParams for Params {
    const PATH: &'static str = "/items/{id}";

    fn to_uri(&self) -> Uri {
        Uri::from_static("/items/1")
    }
}

impl Sealed for Params {}

struct Spec;

impl Sealed for Spec {}

impl RouteSpec for Spec {
    const OP: OperationId = OperationId::from_static("show_item");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const CACHE: CachePlan = CachePlan::public(Duration::from_secs(60), "v1");
    type Params = Params;
    type Body = ();
    type Query = ();
    type Output = Response<http_body_util::Empty<bytes::Bytes>>;
}

fn policy() -> ResponsePolicy {
    ResponsePolicy::from_spec::<Spec>().expect("policy")
}

mod conditional;
mod origins_csp;
mod ranges;
mod security;
mod validator;
