//! Origem, CSP e nonce.

use super::*;

#[test]
fn same_origin_compares_canonical_origin() {
    let request = Request::builder()
        .header(ORIGIN, "https://example.com")
        .body(())
        .expect("request");
    assert!(origin_allowed(
        request.headers(),
        OriginPolicy::SAME_ORIGIN,
        Some("https://example.com")
    ));
    assert!(!origin_allowed(
        request.headers(),
        OriginPolicy::SAME_ORIGIN,
        Some("https://other.example")
    ));
}

#[test]
fn csp_header_has_nonce_and_ancestors() {
    let header = Csp::STRICT.header(Some("abc123"), "https://app.example");
    assert!(header.contains("script-src 'nonce-abc123' 'strict-dynamic'"));
    assert!(!header.contains("script-src 'self'"));
    assert!(header.contains("upgrade-insecure-requests"));
    assert!(header.contains("style-src 'self' 'nonce-abc123'"));
    assert!(header.contains("manifest-src 'self'"));
    assert!(header.contains("img-src 'self' data:"));
}

#[test]
fn static_csp_allows_same_origin_scripts_without_strict_dynamic() {
    let header = Csp::STATIC.header(Some("abc123"), "https://app.example");
    assert!(header.contains("script-src 'self' 'nonce-abc123'"));
    assert!(!header.contains("strict-dynamic"));
    assert!(header.contains("upgrade-insecure-requests"));
    assert!(header.contains("manifest-src 'self'"));
}

#[test]
fn inline_csp_allows_inline_scripts_without_nonce_or_hash() {
    let header = Csp::INLINE.header(Some("abc123"), "https://app.example");
    assert!(header.contains("script-src 'self' 'unsafe-inline'"));
    assert!(!header.contains("nonce-abc123"));
    assert!(!header.contains("strict-dynamic"));
    assert!(header.contains("manifest-src 'self'"));
}

#[test]
fn non_utf8_and_duplicate_origin_are_denied() {
    let invalid = Request::builder()
        .header(ORIGIN, HeaderValue::from_bytes(b"\xff").expect("bytes"))
        .body(())
        .expect("request");
    assert!(!origin_allowed(
        invalid.headers(),
        OriginPolicy::new(&["https://example.com"]),
        Some("https://example.com")
    ));
    let duplicate = Request::builder()
        .header(ORIGIN, "https://example.com")
        .header(ORIGIN, "https://example.com")
        .body(())
        .expect("request");
    assert!(!origin_allowed(
        duplicate.headers(),
        OriginPolicy::new(&["https://example.com"]),
        None
    ));
    let absent = Request::builder().body(()).expect("request");
    assert!(origin_allowed(
        absent.headers(),
        OriginPolicy::SAME_ORIGIN,
        None
    ));
}
