#![allow(
    clippy::expect_used,
    reason = "testes com fixtures deterministas e valores conhecidos"
)]
//! Lint de manifesto: o nome do teste deriva do id da operação.
//!
//! Toda operação registrada precisa de um teste `op_<id sanitizado>` neste
//! arquivo. [`OperationId::test_name`] é o único formato aceito e o registry
//! recusa ids que colidam depois da sanitização. Rota sensível sem rate limit
//! é lint do root: rate limit é política do app, não da operação.

use std::fs;

use http::{Method, Uri};
use router_auy::contract::{
    AuthRequirement, EffectClass, OperationId, PathParams, RouteSpec, sealed::Sealed,
};
use router_auy::registry::{RouteEntry, RouteRegistry};

#[derive(serde::Deserialize)]
struct NoParams;

impl Sealed for NoParams {}

impl PathParams for NoParams {
    const PATH: &'static str = "/ping";

    fn to_uri(&self) -> Uri {
        Uri::from_static("/ping")
    }
}

#[derive(serde::Deserialize)]
struct OrderParams {
    id: String,
}

impl Sealed for OrderParams {}

impl PathParams for OrderParams {
    const PATH: &'static str = "/orders/{id}";

    fn to_uri(&self) -> Uri {
        format!("/orders/{}", self.id).parse().expect("uri")
    }
}

struct Ping;

impl Sealed for Ping {}

impl RouteSpec for Ping {
    const OP: OperationId = OperationId::from_static("ping");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = NoParams;
    type Query = ();
    type Body = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

struct OrderShow;

impl Sealed for OrderShow {}

impl RouteSpec for OrderShow {
    const OP: OperationId = OperationId::from_static("order.show");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = OrderParams;
    type Query = ();
    type Body = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

#[derive(serde::Deserialize)]
struct DashedParams;

impl Sealed for DashedParams {}

impl PathParams for DashedParams {
    const PATH: &'static str = "/dashed/{id}";

    fn to_uri(&self) -> Uri {
        Uri::from_static("/dashed/1")
    }
}

struct DashedOrder;

impl Sealed for DashedOrder {}

impl RouteSpec for DashedOrder {
    const OP: OperationId = OperationId::from_static("order-show");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = DashedParams;
    type Query = ();
    type Body = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

fn registry() -> RouteRegistry {
    RouteRegistry::build(vec![
        RouteEntry::from_spec::<Ping>().expect("ping"),
        RouteEntry::from_spec::<OrderShow>().expect("order"),
    ])
    .expect("registry")
}

#[test]
fn op_ping() {
    assert!(
        registry()
            .resolve(OperationId::from_static("ping"))
            .is_some()
    );
}

#[test]
fn op_order_show() {
    assert!(
        registry()
            .resolve(OperationId::from_static("order.show"))
            .is_some()
    );
}

#[test]
fn every_operation_has_a_test() {
    let source = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/manifest_lint.rs"
    ))
    .expect("fonte do lint");
    for op in registry().operations() {
        let name = op.test_name();
        assert!(
            source.contains(&format!("fn {name}(")),
            "op {op} sem teste {name}"
        );
    }
}

#[test]
fn colliding_test_names_are_rejected() {
    let result = RouteRegistry::build(vec![
        RouteEntry::from_spec::<OrderShow>().expect("order"),
        RouteEntry::from_spec::<DashedOrder>().expect("dash"),
    ]);
    assert!(matches!(
        result,
        Err(router_auy::error::RouteError::PolicyMismatch { .. })
    ));
}
