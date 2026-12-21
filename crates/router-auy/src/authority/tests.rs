//! Testes unitários da autoridade por requisição.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use http::{HeaderMap, HeaderValue};

use super::{CsrfConfig, IpPolicy, IpPolicySet, TrustedProxies, client_ip};
use crate::error::RouteError;

#[test]
fn csrf_token_is_bound_to_session() {
    let config = CsrfConfig::new(b"secret".to_vec(), "__Host-session");
    let first = config.token("session-a").expect("token");
    let second = config.token("session-b").expect("token");
    assert_ne!(first, second);
}

#[test]
fn csrf_names_are_configurable_but_prefixed() {
    let config = CsrfConfig::new(
        b"0123456789abcdef0123456789abcdef".to_vec(),
        "__Host-session",
    )
    .with_names("__Host-form-token", "x-form-token");
    assert!(config.validate_config().is_ok());
    let bad = CsrfConfig::new(
        b"0123456789abcdef0123456789abcdef".to_vec(),
        "__Host-session",
    )
    .with_names("csrf", "x-csrf");
    assert!(bad.validate_config().is_err());
}

#[test]
fn csrf_validation_rejects_missing_token() {
    let config = CsrfConfig::new(b"secret".to_vec(), "__Host-session");
    let mut headers = HeaderMap::new();
    headers.insert(
        http::header::COOKIE,
        HeaderValue::from_static("__Host-session=abc"),
    );
    assert!(matches!(
        config.validate(&headers),
        Err(RouteError::CsrfInvalid)
    ));
}

#[test]
fn untrusted_forwarded_for_is_ignored() {
    let peer = SocketAddr::from((Ipv4Addr::new(10, 0, 0, 1), 1234));
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", HeaderValue::from_static("203.0.113.9"));
    let trusted = TrustedProxies::default();
    assert_eq!(
        client_ip(Some(peer), &headers, &trusted),
        Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)))
    );
}

#[test]
fn trusted_chain_is_walked_right_to_left() {
    let peer = SocketAddr::from((Ipv4Addr::new(10, 0, 0, 1), 1234));
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-forwarded-for",
        HeaderValue::from_static("198.51.100.7, 203.0.113.9"),
    );
    let trusted = TrustedProxies::parse(&["10.0.0.0/8", "203.0.113.0/24"]).expect("cidrs");
    assert_eq!(
        client_ip(Some(peer), &headers, &trusted),
        Some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7)))
    );
}

#[test]
fn ip_policy_denies_before_allowing() {
    let policy = IpPolicySet::parse(IpPolicy::allow(&["10.0.0.0/8"]).with_deny(&["10.1.0.0/16"]))
        .expect("policy");
    assert!(policy.allows(IpAddr::V4(Ipv4Addr::new(10, 2, 0, 1))));
    assert!(!policy.allows(IpAddr::V4(Ipv4Addr::new(10, 1, 0, 1))));
    assert!(!policy.allows(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))));
}

#[test]
fn forwarded_chain_respects_trusted_proxies() {
    let peer = SocketAddr::from((Ipv4Addr::new(10, 0, 0, 1), 1234));
    let mut headers = HeaderMap::new();
    headers.insert(
        "forwarded",
        HeaderValue::from_static(
            "for=198.51.100.7;proto=https;by=203.0.113.9;secret=x, for=203.0.113.9",
        ),
    );
    let trusted = TrustedProxies::parse(&["10.0.0.0/8", "203.0.113.0/24"]).expect("cidrs");
    assert_eq!(
        client_ip(Some(peer), &headers, &trusted),
        Some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7)))
    );
}

#[test]
fn forwarded_quoted_and_bracketed_nodes_are_parsed() {
    let peer = SocketAddr::from((Ipv4Addr::new(10, 0, 0, 1), 1234));
    let trusted = TrustedProxies::parse(&["10.0.0.0/8"]).expect("cidrs");
    let mut headers = HeaderMap::new();
    headers.insert(
        "forwarded",
        HeaderValue::from_static("for=\"203.0.113.9\";host=example.test"),
    );
    assert_eq!(
        client_ip(Some(peer), &headers, &trusted),
        Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9)))
    );
    headers.insert(
        "forwarded",
        HeaderValue::from_static("for=\"[2001:db8::9]:443\""),
    );
    assert_eq!(
        client_ip(Some(peer), &headers, &trusted),
        Some("2001:db8::9".parse::<IpAddr>().expect("ipv6"))
    );
}

#[test]
fn forwarded_untrusted_peer_and_obfuscated_nodes_are_ignored() {
    let peer = SocketAddr::from((Ipv4Addr::new(192, 0, 2, 1), 1234));
    let trusted = TrustedProxies::parse(&["10.0.0.0/8"]).expect("cidrs");
    let mut headers = HeaderMap::new();
    headers.insert("forwarded", HeaderValue::from_static("for=203.0.113.9"));
    assert_eq!(
        client_ip(Some(peer), &headers, &trusted),
        Some(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)))
    );
    let peer = SocketAddr::from((Ipv4Addr::new(10, 0, 0, 1), 1234));
    headers.insert(
        "forwarded",
        HeaderValue::from_static("for=unknown, for=_hidden"),
    );
    assert_eq!(
        client_ip(Some(peer), &headers, &trusted),
        Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)))
    );
}

#[test]
fn forwarded_takes_precedence_over_legacy_xff() {
    let peer = SocketAddr::from((Ipv4Addr::new(10, 0, 0, 1), 1234));
    let trusted = TrustedProxies::parse(&["10.0.0.0/8"]).expect("cidrs");
    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", HeaderValue::from_static("198.51.100.7"));
    headers.insert("forwarded", HeaderValue::from_static("for=203.0.113.9"));
    assert_eq!(
        client_ip(Some(peer), &headers, &trusted),
        Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9)))
    );
}
