//! Testes da superfície imutável de assets.

use std::borrow::Cow;
use std::collections::BTreeMap;

#[cfg(feature = "axum-adapter")]
use http::{HeaderMap, HeaderValue, Method, StatusCode, header};
#[cfg(feature = "axum-adapter")]
use http_body::Body as _;

#[cfg(feature = "axum-adapter")]
use super::REPR_DIGEST;
use super::{Asset, AssetKey, AssetSource, AssetVersion, base64_standard, decode_path};

#[test]
fn key_rejects_traversal_and_empty_segments() {
    assert!(AssetKey::try_new("app.css").is_some());
    assert!(AssetKey::try_new("css/app.css").is_some());
    assert!(AssetKey::try_new("../etc/passwd").is_none());
    assert!(AssetKey::try_new("css/../secret").is_none());
    assert!(AssetKey::try_new("css//app.css").is_none());
    assert!(AssetKey::try_new("/app.css").is_none());
    assert!(AssetKey::try_new("css\\app.css").is_none());
}

#[test]
fn decode_is_borrowed_without_escapes() {
    let decoded = decode_path("css/app.css").expect("válido");
    assert!(matches!(decoded, Cow::Borrowed("css/app.css")));
    assert_eq!(decode_path("css%2Fapp.css").as_deref(), Some("css/app.css"));
    assert_eq!(decode_path("%2e%2e/secret").as_deref(), Some("../secret"));
    assert!(decode_path("%zz").is_none());
    assert!(decode_path("%ff").is_none());
}

#[test]
fn etag_is_content_identity() {
    let one = Asset::new("body", "text/css", None).expect("asset");
    let same = Asset::new("body", "text/css", None).expect("asset");
    let other = Asset::new("body!", "text/css", None).expect("asset");
    assert_eq!(one.etag(), same.etag());
    assert_eq!(one.version().as_str(), &one.etag().opaque()[..12]);
    assert_eq!(one.version(), AssetVersion::from_bytes(b"body"));
    assert_eq!(
        one.version(),
        AssetVersion::from_digest(&commons_auy::spec::digest(b"body"))
    );
    assert_ne!(one.version(), other.version());
    assert!(
        one.repr_digest()
            .to_str()
            .expect("ascii")
            .starts_with("sha-256=:")
    );
    assert_ne!(one.repr_digest(), other.repr_digest());
}

#[test]
fn base64_standard_follows_rfc_4648_vectors() {
    for (input, expected) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
    ] {
        assert_eq!(base64_standard(input.as_bytes()), expected);
    }
}

#[test]
fn manifest_source_is_exact_match() {
    let mut manifest = BTreeMap::new();
    manifest.insert("app.css", Asset::new("x", "text/css", None).expect("asset"));
    let key = AssetKey::try_new("app.css").expect("chave");
    assert!(AssetSource::get(&manifest, &key).is_some());
    let key = AssetKey::try_new("app.js").expect("chave");
    assert!(AssetSource::get(&manifest, &key).is_none());
}

#[cfg(feature = "axum-adapter")]
#[test]
fn document_response_covers_conditional_head_and_digest() {
    let asset = Asset::new("documento", "text/html; charset=utf-8", None).expect("asset");
    let mut headers = HeaderMap::new();

    let ok = asset.document_response(&Method::GET, &headers);
    assert_eq!(ok.status(), StatusCode::OK);
    assert_eq!(ok.headers()[header::CACHE_CONTROL], "public, no-cache");
    assert_eq!(
        ok.headers().get(header::CONTENT_LENGTH),
        Some(asset.length_header())
    );
    assert_eq!(ok.headers().get(REPR_DIGEST), Some(asset.repr_digest()));
    let expected = u64::try_from(asset.len()).unwrap_or(u64::MAX);
    assert_eq!(ok.into_body().size_hint().exact(), Some(expected));

    headers.insert(header::IF_NONE_MATCH, asset.etag_header().clone());
    let not_modified = asset.document_response(&Method::GET, &headers);
    assert_eq!(not_modified.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        not_modified.headers().get(header::ETAG),
        Some(asset.etag_header())
    );
    assert_eq!(
        not_modified.headers().get(REPR_DIGEST),
        Some(asset.repr_digest())
    );

    headers.insert(header::IF_NONE_MATCH, HeaderValue::from_static("*"));
    assert_eq!(
        asset.document_response(&Method::GET, &headers).status(),
        StatusCode::NOT_MODIFIED
    );

    headers.remove(header::IF_NONE_MATCH);
    headers.insert(header::IF_MATCH, HeaderValue::from_static("\"outro\""));
    assert_eq!(
        asset.document_response(&Method::GET, &headers).status(),
        StatusCode::PRECONDITION_FAILED
    );

    headers.remove(header::IF_MATCH);
    let head = asset.document_response(&Method::HEAD, &headers);
    assert_eq!(head.status(), StatusCode::OK);
    assert_eq!(head.into_body().size_hint().exact(), Some(0));
}
