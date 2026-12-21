//! Pré-condições com validadores fracos e `If-None-Match: *`.

use super::*;

#[test]
fn weak_comparison_ignores_prefix() {
    let policy = policy();
    let uri: Uri = "/items/1".parse().expect("uri");
    let etag = policy.validator(&uri).expect("etag");
    let request = Request::builder()
        .header(IF_NONE_MATCH, format!("W/\"{}\"", etag.opaque()))
        .body(())
        .expect("request");
    assert_eq!(
        evaluate_conditional(&request, &policy, Some(&etag)),
        Conditional::NotModified
    );
}

#[test]
fn if_match_is_ignored_for_weak_validator() {
    let policy = policy();
    let uri: Uri = "/items/1".parse().expect("uri");
    let etag = policy.validator(&uri).expect("etag");
    let request = Request::builder()
        .method(Method::POST)
        .header(IF_MATCH, "W/\"other\"")
        .body(())
        .expect("request");
    assert_eq!(
        evaluate_conditional(&request, &policy, Some(&etag)),
        Conditional::Proceed
    );
}

#[test]
fn if_none_match_star_does_not_invent_304() {
    let policy = policy();
    let uri: Uri = "/items/1".parse().expect("uri");
    let etag = policy.validator(&uri).expect("etag");
    let request = Request::builder()
        .header(IF_NONE_MATCH, "*")
        .body(())
        .expect("request");
    assert_eq!(
        evaluate_conditional(&request, &policy, Some(&etag)),
        Conditional::Proceed
    );
}
