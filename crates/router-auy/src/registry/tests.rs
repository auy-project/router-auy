//! Testes do registry fechado.

use http::Method;

use super::RouteEntry;
use crate::contract::{
    AuthRequirement, CachePlan, CookiePolicy, CsrfRoute, EffectClass, OperationId, OriginPolicy,
    PathParams, RouteSpec, Visibility,
};
use crate::error::RouteError;
use crate::registry::{RouteRegistry, validate_entry};

#[derive(serde::Deserialize)]
struct TestParams;

impl PathParams for TestParams {
    const PATH: &'static str = "/a";

    fn to_uri(&self) -> http::Uri {
        http::Uri::from_static("/a")
    }
}

impl crate::contract::sealed::Sealed for TestParams {}

struct TestSpec;

impl crate::contract::sealed::Sealed for TestSpec {}

impl RouteSpec for TestSpec {
    const OP: OperationId = OperationId::from_static("show");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    type Params = TestParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

fn entry(op: &'static str, method: Method, path: &'static str) -> RouteEntry {
    let mut entry = RouteEntry::from_spec::<TestSpec>().expect("entry");
    entry.op = OperationId::try_new(op).expect("op");
    entry.method = method;
    entry.path = path;
    entry
}

#[test]
fn duplicate_operation_is_rejected() {
    let error = RouteRegistry::build(vec![
        entry("show", Method::GET, "/a"),
        entry("show", Method::POST, "/b"),
    ])
    .expect_err("duplicate");
    assert!(matches!(error, RouteError::DuplicateOperation { .. }));
}

#[test]
fn normalized_conflict_is_rejected() {
    let error = RouteRegistry::build(vec![
        entry("first", Method::GET, "/users/{id}"),
        entry("second", Method::GET, "/users/{name}"),
    ])
    .expect_err("conflict");
    assert!(matches!(error, RouteError::RouteConflict { .. }));
}

#[test]
fn static_and_param_coexist() {
    let registry = RouteRegistry::build(vec![
        entry("static", Method::GET, "/users/me"),
        entry("dynamic", Method::GET, "/users/{id}"),
    ])
    .expect("registry");
    assert_eq!(registry.entries().len(), 2);
}

#[test]
fn unknown_operation_resolves_none() {
    let registry = RouteRegistry::build(vec![entry("show", Method::GET, "/a")]).expect("registry");
    assert!(
        registry
            .resolve(OperationId::from_static("missing"))
            .is_none()
    );
}

#[test]
fn operations_are_canonical() {
    let registry = RouteRegistry::build(vec![
        entry("zeta", Method::GET, "/z"),
        entry("alpha", Method::GET, "/a"),
    ])
    .expect("registry");
    assert_eq!(
        registry.operations().collect::<Vec<_>>(),
        vec![
            OperationId::from_static("alpha"),
            OperationId::from_static("zeta")
        ]
    );
}

macro_rules! spec_variant {
    ($name:ident, method: $method:expr, effect: $effect:expr $(, $key:ident : $ty:ty = $value:expr)*) => {
        struct $name;
        impl crate::contract::sealed::Sealed for $name {}
        impl RouteSpec for $name {
            const OP: OperationId = OperationId::from_static(stringify!($name));
            const METHOD: Method = $method;
            const AUTH: AuthRequirement = AuthRequirement::Public;
            const EFFECT: EffectClass = $effect;
            type Params = TestParams;
            type Body = ();
            type Query = ();
            type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
            $( const $key: $ty = $value; )*
        }
    };
}

spec_variant!(MutatingGet, method: Method::GET, effect: EffectClass::Mutating);
spec_variant!(
    PublicNoMaxAge,
    method: Method::GET,
    effect: EffectClass::ReadOnly,
    CACHE: CachePlan = CachePlan {
        visibility: Visibility::Public,
        max_age: None,
        s_maxage: None,
        immutable: false,
        cache_version: None,
        version: "v",
        last_modified: None,
    }
);
spec_variant!(
    ImmutableNoMaxAge,
    method: Method::GET,
    effect: EffectClass::ReadOnly,
    CACHE: CachePlan = CachePlan {
        visibility: Visibility::Private,
        max_age: None,
        s_maxage: None,
        immutable: true,
        cache_version: None,
        version: "v",
        last_modified: None,
    }
);
spec_variant!(
    StaticHeadNoValidator,
    method: Method::HEAD,
    effect: EffectClass::ReadOnly,
    HEAD_STATIC: bool = true
);
spec_variant!(
    ExemptBlankReason,
    method: Method::GET,
    effect: EffectClass::ReadOnly,
    CSRF: CsrfRoute = CsrfRoute::Exempt(" "),
    ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"])
);
spec_variant!(
    ExemptNoOrigins,
    method: Method::GET,
    effect: EffectClass::ReadOnly,
    CSRF: CsrfRoute = CsrfRoute::Exempt("webhook assinado")
);
spec_variant!(
    ExemptWithCookie,
    method: Method::GET,
    effect: EffectClass::ReadOnly,
    CSRF: CsrfRoute = CsrfRoute::Exempt("webhook assinado"),
    ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]),
    COOKIE: CookiePolicy = CookiePolicy::session("__Host-session")
);
spec_variant!(
    ExemptWithOrigin,
    method: Method::GET,
    effect: EffectClass::ReadOnly,
    CSRF: CsrfRoute = CsrfRoute::Exempt("webhook assinado"),
    ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"])
);
spec_variant!(
    CapabilityNoOrigins,
    method: Method::PUT,
    effect: EffectClass::Mutating,
    CSRF: CsrfRoute = CsrfRoute::Capability("upload assinado")
);

struct StatelessNoOrigins;

impl crate::contract::sealed::Sealed for StatelessNoOrigins {}

impl RouteSpec for StatelessNoOrigins {
    const OP: OperationId = OperationId::from_static("StatelessNoOrigins");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const CSRF: CsrfRoute = CsrfRoute::Stateless("ticket anônimo");
    type Params = TestParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

struct StatelessAuthenticated;

impl crate::contract::sealed::Sealed for StatelessAuthenticated {}

impl RouteSpec for StatelessAuthenticated {
    const OP: OperationId = OperationId::from_static("StatelessAuthenticated");
    const METHOD: Method = Method::POST;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const CSRF: CsrfRoute = CsrfRoute::Stateless("ticket anônimo");
    type Params = TestParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

struct CapabilityAuthenticated;

impl crate::contract::sealed::Sealed for CapabilityAuthenticated {}

impl RouteSpec for CapabilityAuthenticated {
    const OP: OperationId = OperationId::from_static("CapabilityAuthenticated");
    const METHOD: Method = Method::PUT;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated;
    const EFFECT: EffectClass = EffectClass::Mutating;
    const CSRF: CsrfRoute = CsrfRoute::Capability("upload assinado");
    type Params = TestParams;
    type Body = ();
    type Query = ();
    type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
}

fn spec_error<R: RouteSpec>() -> RouteError {
    let entry = RouteEntry::from_spec::<R>().expect("entry");
    validate_entry(&entry).expect_err("spec deveria ser recusada")
}

#[test]
fn safe_method_cannot_mutate() {
    assert!(matches!(
        spec_error::<MutatingGet>(),
        RouteError::PolicyMismatch { .. }
    ));
}

#[test]
fn public_cache_requires_freshness() {
    assert!(matches!(
        spec_error::<PublicNoMaxAge>(),
        RouteError::PolicyMismatch { .. }
    ));
}

#[test]
fn immutable_cache_requires_max_age() {
    assert!(matches!(
        spec_error::<ImmutableNoMaxAge>(),
        RouteError::PolicyMismatch { .. }
    ));
}

#[test]
fn static_head_requires_validator() {
    assert!(matches!(
        spec_error::<StaticHeadNoValidator>(),
        RouteError::PolicyMismatch { .. }
    ));
}

#[test]
fn csrf_exemption_requires_reason() {
    assert!(matches!(
        spec_error::<ExemptBlankReason>(),
        RouteError::PolicyMismatch { .. }
    ));
}

#[test]
fn csrf_exemption_requires_origin_allowlist() {
    assert!(matches!(
        spec_error::<ExemptNoOrigins>(),
        RouteError::PolicyMismatch { .. }
    ));
}

#[test]
fn csrf_exemption_refuses_session_cookie() {
    assert!(matches!(
        spec_error::<ExemptWithCookie>(),
        RouteError::PolicyMismatch { .. }
    ));
}

#[test]
fn csrf_exemption_with_origin_is_accepted() {
    let entry = RouteEntry::from_spec::<ExemptWithOrigin>().expect("entry");
    assert!(entry.csrf().is_exempt());
    assert!(validate_entry(&entry).is_ok());
}

#[test]
fn csrf_capability_requires_public_auth_without_origin_allowlist() {
    let entry = RouteEntry::from_spec::<CapabilityNoOrigins>().expect("entry");
    assert!(entry.csrf().is_capability());
    assert!(entry.csrf().skips_csrf());
    assert!(validate_entry(&entry).is_ok());
    assert!(matches!(
        spec_error::<CapabilityAuthenticated>(),
        RouteError::PolicyMismatch { .. }
    ));
}

#[test]
fn csrf_stateless_requires_public_auth_without_session_cookie() {
    let entry = RouteEntry::from_spec::<StatelessNoOrigins>().expect("entry");
    assert!(entry.csrf().is_stateless());
    assert!(entry.csrf().skips_csrf());
    assert!(!entry.csrf().is_capability());
    assert!(validate_entry(&entry).is_ok());
    assert!(matches!(
        spec_error::<StatelessAuthenticated>(),
        RouteError::PolicyMismatch { .. }
    ));
}

// Ajuda a inferência do trait em teste de compilação.
fn _assert_spec<R: RouteSpec>() {}
