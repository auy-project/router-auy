#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::{
    AssetKey, AssetSource, HeaderMap, HeaderValue, Method, REPR_DIGEST, RangeDecision, Response,
    StatusCode, Uri, auy_trace, decode_path, etag_matches, evaluate_range, header,
    unsatisfiable_content_range, versioned_cache,
};

use crate::asset::Asset;

/// Serve um asset do manifesto: `ETag` do hash, `Range` de uma faixa, `HEAD` sem corpo.
pub fn serve_asset(
    source: &dyn AssetSource,
    prefix: &str,
    uri: &Uri,
    headers: &HeaderMap,
    method: &Method,
) -> Response {
    auy_trace!(internal, "route", "route.asset.serve", {
        serve_asset_inner(source, prefix, uri, headers, method)
    })
}

pub fn serve_asset_inner(
    source: &dyn AssetSource,
    prefix: &str,
    uri: &Uri,
    headers: &HeaderMap,
    method: &Method,
) -> Response {
    let Some(raw) = uri
        .path()
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('/'))
    else {
        return asset_not_found();
    };
    let Some(decoded) = decode_path(raw) else {
        return asset_not_found();
    };
    let Some(key) = AssetKey::try_new(&decoded) else {
        return asset_not_found();
    };
    let Some(asset) = source.get(&key) else {
        return asset_not_found();
    };
    let Some(cache) = versioned_cache(asset.version(), uri) else {
        return asset_not_found();
    };
    let length = u64::try_from(asset.len()).unwrap_or(u64::MAX);

    if let Some(value) = headers.get(header::IF_MATCH)
        && !etag_matches(value, asset.etag(), true)
    {
        let mut response = Response::new(axum::body::Body::empty());
        *response.status_mut() = StatusCode::PRECONDITION_FAILED;
        return response;
    }
    if let Some(value) = headers.get(header::IF_NONE_MATCH)
        && etag_matches(value, asset.etag(), false)
    {
        return not_modified_asset(asset, cache);
    }

    let range = evaluate_range(headers, asset.etag(), length);
    let is_head = method == Method::HEAD;
    let (mut response, content_length) = match range {
        RangeDecision::Unsatisfiable => {
            let mut response = Response::new(axum::body::Body::empty());
            *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
            if let Ok(value) = unsatisfiable_content_range(length) {
                response.headers_mut().insert(header::CONTENT_RANGE, value);
            }
            response.headers_mut().insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            return response;
        }
        RangeDecision::Partial(range) => {
            let start = range.start();
            let end = range.end();
            let body = if is_head {
                axum::body::Body::empty()
            } else {
                axum::body::Body::from(asset.slice(start, end))
            };
            let mut response = Response::new(body);
            *response.status_mut() = StatusCode::PARTIAL_CONTENT;
            if let Ok(value) = range.content_range(length) {
                response.headers_mut().insert(header::CONTENT_RANGE, value);
            }
            (response, Some(range.byte_len()))
        }
        RangeDecision::Full => {
            let body = if is_head {
                axum::body::Body::empty()
            } else {
                axum::body::Body::from(asset.bytes().clone())
            };
            (Response::new(body), None)
        }
    };
    let out = response.headers_mut();
    out.insert(header::ETAG, asset.etag_header().clone());
    out.insert(REPR_DIGEST, asset.repr_digest().clone());
    out.insert(header::CACHE_CONTROL, cache.clone());
    out.insert(header::CONTENT_TYPE, asset.content_type().clone());
    out.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    out.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(last_modified) = asset.last_modified() {
        out.insert(header::LAST_MODIFIED, last_modified.clone());
    }
    match content_length {
        Some(content_length) => {
            if let Ok(value) = HeaderValue::from_str(&content_length.to_string()) {
                out.insert(header::CONTENT_LENGTH, value);
            }
        }
        None => {
            out.insert(header::CONTENT_LENGTH, asset.length_header().clone());
        }
    }
    response
}

fn not_modified_asset(asset: &Asset, cache: &HeaderValue) -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::NOT_MODIFIED;
    let out = response.headers_mut();
    out.insert(header::ETAG, asset.etag_header().clone());
    out.insert(REPR_DIGEST, asset.repr_digest().clone());
    out.insert(header::CACHE_CONTROL, cache.clone());
    response
}

pub fn asset_not_found() -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}
