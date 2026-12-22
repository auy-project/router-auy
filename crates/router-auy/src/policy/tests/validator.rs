//! Validador por URL, `Vary` e respostas com cache no handler.

use super::*;

#[test]
fn validator_is_per_url() {
    let policy = policy();
    let first = policy
        .validator(&"/items/1".parse().expect("uri"))
        .expect("etag");
    let second = policy
        .validator(&"/items/2".parse().expect("uri"))
        .expect("etag");
    let query = policy
        .validator(&"/items/1?page=2".parse().expect("uri"))
        .expect("etag");
    assert_ne!(first, second);
    assert_ne!(first, query);
}

#[test]
fn private_route_has_no_validator() {
    let mut policy = policy();
    policy.etag_prefix = None;
    let policy = policy;
    assert!(
        policy
            .validator(&"/items/1".parse().expect("uri"))
            .is_none()
    );
}

struct VarySpec;

impl Sealed for VarySpec {}

impl RouteSpec for VarySpec {
    const OP: OperationId = OperationId::from_static("vary_item");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const CACHE: CachePlan = CachePlan::public(Duration::from_secs(60), "v1");
    const VARY: &'static [&'static str] = &["accept-language", "accept"];
    type Params = Params;
    type Body = ();
    type Query = ();
    type Output = Response<http_body_util::Empty<bytes::Bytes>>;
}

struct HandlerCacheSpec;

impl Sealed for HandlerCacheSpec {}

impl RouteSpec for HandlerCacheSpec {
    const OP: OperationId = OperationId::from_static("handler_vary");
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Public;
    const EFFECT: EffectClass = EffectClass::ReadOnly;
    const HANDLER_CACHE: bool = true;
    const VARY: &'static [&'static str] = &["accept-language"];
    type Params = Params;
    type Body = ();
    type Query = ();
    type Output = Response<http_body_util::Empty<bytes::Bytes>>;
}

#[test]
fn validator_covers_declared_vary_values_in_stable_order() {
    let policy = ResponsePolicy::from_spec::<VarySpec>().expect("policy");
    assert_eq!(
        policy
            .vary()
            .iter()
            .map(HeaderName::as_str)
            .collect::<Vec<_>>(),
        ["accept", "accept-language"]
    );
    let uri: Uri = "/items/1".parse().expect("uri");
    let english = Request::builder()
        .header("accept-language", "en")
        .body(())
        .expect("request");
    let french = Request::builder()
        .header("accept-language", "fr")
        .body(())
        .expect("request");
    let first = policy.validator_for(&uri, english.headers());
    assert_ne!(first, policy.validator_for(&uri, french.headers()));
    assert_eq!(first, policy.validator_for(&uri, english.headers()));
    let both = Request::builder()
        .header("accept-language", "en")
        .header("accept-language", "fr")
        .body(())
        .expect("request");
    let reordered = Request::builder()
        .header("accept-language", "fr")
        .header("accept-language", "en")
        .body(())
        .expect("request");
    assert_eq!(
        policy.validator_for(&uri, both.headers()),
        policy.validator_for(&uri, reordered.headers())
    );
}

#[test]
fn handler_cache_keeps_vary() {
    let policy = ResponsePolicy::from_spec::<HandlerCacheSpec>().expect("policy");
    let mut response = Response::new(http_body_util::Empty::<bytes::Bytes>::new());
    policy.apply(&mut response, None, None).expect("apply");
    assert_eq!(
        response
            .headers()
            .get(VARY)
            .and_then(|value| value.to_str().ok()),
        Some("accept-language")
    );
    let etag = ETag::weak("test").expect("etag");
    policy
        .apply_not_modified(&mut response, Some(&etag))
        .expect("304");
    assert_eq!(
        response
            .headers()
            .get(VARY)
            .and_then(|value| value.to_str().ok()),
        Some("accept-language")
    );
}

#[test]
fn handler_cache_forces_no_store_on_error_and_redirect() {
    let policy = ResponsePolicy::from_spec::<HandlerCacheSpec>().expect("policy");
    for status in [
        http::StatusCode::SEE_OTHER,
        http::StatusCode::INTERNAL_SERVER_ERROR,
    ] {
        let mut response = Response::new(http_body_util::Empty::<bytes::Bytes>::new());
        *response.status_mut() = status;
        policy.apply(&mut response, None, None).expect("apply");
        assert_eq!(
            response
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|value| value.to_str().ok()),
            Some("no-store"),
            "status {status}"
        );
    }
    let mut response = Response::new(http_body_util::Empty::<bytes::Bytes>::new());
    *response.status_mut() = http::StatusCode::NOT_MODIFIED;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, no-cache"),
    );
    policy.apply(&mut response, None, None).expect("apply");
    assert_eq!(
        response
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("public, no-cache")
    );
}
