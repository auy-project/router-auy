//! Cache-Control e headers de segurança.

use super::*;

#[test]
fn cache_control_no_store_has_no_max_age() {
    let plan = CachePlan {
        max_age: Some(Duration::from_secs(60)),
        ..CachePlan::NO_STORE
    };
    assert_eq!(cache_control(plan), "no-store");
}

#[test]
fn modern_security_headers_split_by_response_kind() {
    let values = SecurityHeaders::MODERN.to_headers(Some("https://example.com"));
    let names = |list: &[(HeaderName, HeaderValue)]| {
        list.iter()
            .map(|(name, _)| name.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(values.always()),
        vec!["cross-origin-resource-policy", "strict-transport-security"]
    );
    assert_eq!(
        names(values.documents()),
        vec!["cross-origin-opener-policy", "permissions-policy"]
    );
}

#[test]
fn hsts_omits_subdomains_by_default() {
    let hsts = |values: SecurityValues| {
        values
            .always()
            .iter()
            .find(|(name, _)| name == header::STRICT_TRANSPORT_SECURITY)
            .map(|(_, value)| value.to_str().expect("ascii").to_owned())
    };
    assert_eq!(
        hsts(SecurityHeaders::MODERN.to_headers(Some("https://example.com"))),
        Some("max-age=63072000".to_owned())
    );
    assert_eq!(
        hsts(
            SecurityHeaders::MODERN
                .include_subdomains(true)
                .to_headers(Some("https://example.com"))
        ),
        Some("max-age=63072000; includeSubDomains".to_owned())
    );
    assert_eq!(
        hsts(SecurityHeaders::MODERN.to_headers(Some("http://localhost:3000"))),
        None
    );
}
