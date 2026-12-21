#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::{
    AssetKey, AssetSource, ETag, HeaderMap, HeaderValue, Method, REPR_DIGEST, RangeSpec, Response,
    StatusCode, Uri, auy_trace, decode_path, etag_matches, header, parse_range,
};

use crate::asset::Asset;

/// Único cache permitido para asset: o `v` da URL precisa ser o hash do conteúdo.
pub static ASSET_CACHE: HeaderValue =
    HeaderValue::from_static("public, max-age=31536000, immutable");

/// Só libera cache longo quando `?v=` é exatamente a versão canônica do asset.
fn asset_cache(asset: &Asset, uri: &Uri) -> Option<&'static HeaderValue> {
    let declared = uri
        .query()?
        .split('&')
        .find_map(|part| part.strip_prefix("v="))?;
    (declared == asset.version().as_str()).then_some(&ASSET_CACHE)
}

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
    let Some(cache) = asset_cache(asset, uri) else {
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

    let range = asset_range(headers, asset.etag(), length);
    let is_head = method == Method::HEAD;
    let (mut response, content_length) = match range {
        Some(Err(())) => {
            let mut response = Response::new(axum::body::Body::empty());
            *response.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
            let out = response.headers_mut();
            out.insert(
                header::CONTENT_RANGE,
                asset.unsatisfiable_range_header().clone(),
            );
            out.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            return response;
        }
        Some(Ok((start, end))) => {
            let body = if is_head {
                axum::body::Body::empty()
            } else {
                axum::body::Body::from(asset.slice(start, end))
            };
            let mut response = Response::new(body);
            *response.status_mut() = StatusCode::PARTIAL_CONTENT;
            if let Ok(value) = HeaderValue::from_str(&format!("bytes {start}-{end}/{length}")) {
                response.headers_mut().insert(header::CONTENT_RANGE, value);
            }
            (response, Some(end.saturating_sub(start).saturating_add(1)))
        }
        None => {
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

/// `If-Range` só aceita a faixa quando representa o mesmo `ETag`.
pub fn if_range_ok(headers: &HeaderMap, etag: &ETag) -> bool {
    headers.get(header::IF_RANGE).is_none_or(|value| {
        value
            .to_str()
            .is_ok_and(|text| text.trim().trim_matches('"') == etag.opaque())
    })
}

/// Converte o parser canônico em limites inclusivos; `None` ignora `Range`.
pub type AssetRange = Option<Result<(u64, u64), ()>>;

/// Intervalo inclusivo derivado do header `Range`.
pub fn asset_range(headers: &HeaderMap, etag: &ETag, length: u64) -> AssetRange {
    let value = headers.get(header::RANGE)?;
    // RFC 9110 §14.2: várias faixas podem ser ignoradas; responde a
    // representação completa em vez de devolver `416`.
    if value.to_str().is_ok_and(|text| text.contains(',')) {
        return None;
    }
    if !if_range_ok(headers, etag) {
        return None;
    }
    if length == 0 {
        return Some(Err(()));
    }
    match parse_range(value.to_str().ok()?, length)? {
        Ok(RangeSpec::FromTo(start, end)) => Some(Ok((start, end))),
        Ok(RangeSpec::From(start)) => Some(Ok((start, length.saturating_sub(1)))),
        Ok(RangeSpec::Suffix(suffix)) => Some(Ok((
            length.saturating_sub(suffix),
            length.saturating_sub(1),
        ))),
        Err(()) => Some(Err(())),
    }
}
