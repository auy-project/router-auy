#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Pré-condições HTTP e ranges simples para assets em memória.

use std::time::UNIX_EPOCH;

use commons_auy::auy_trace;

use http::header::{IF_MATCH, IF_MODIFIED_SINCE, IF_NONE_MATCH, IF_UNMODIFIED_SINCE};
use http::{HeaderMap, HeaderValue, Method, Request};

use super::headers::ResponsePolicy;
use crate::contract::{Conditional, ETag};

/// Avalia pré-condições antes do caso de uso.
///
/// Sem validador não há decisão condicional: `If-Match`, `If-None-Match` e
/// `If-Modified-Since` são ignorados, porque não existe representação corrente
/// para comparar. `If-None-Match: *` também segue adiante: a existência do
/// recurso só o caso de uso conhece, e um `304` inventado esconderia o `404`.
/// Para uma representação cuja existência já é conhecida, use
/// `evaluate_conditional_asset`: lá `If-None-Match: *` decide `304`/`412`.
pub fn evaluate_conditional<B>(
    request: &Request<B>,
    policy: &ResponsePolicy,
    validator: Option<&ETag>,
) -> Conditional {
    auy_trace!(public, "route", "route.policy.evaluate_conditional", {
        evaluate_conditional_parts(
            request.method(),
            request.headers(),
            validator,
            policy.cache().last_modified,
            false,
        )
    })
}

#[cfg(feature = "axum-adapter")]
/// Avalia pré-condições para uma representação cuja existência é conhecida.
pub fn evaluate_conditional_asset(
    method: &Method,
    headers: &HeaderMap,
    etag: &ETag,
    last_modified: Option<u64>,
) -> Conditional {
    evaluate_conditional_parts(method, headers, Some(etag), last_modified, true)
}

fn evaluate_conditional_parts(
    method: &Method,
    headers: &HeaderMap,
    validator: Option<&ETag>,
    last_modified: Option<u64>,
    known: bool,
) -> Conditional {
    let Some(etag) = validator else {
        return Conditional::Proceed;
    };

    let safe = matches!(*method, Method::GET | Method::HEAD);

    if let Some(value) = headers.get(IF_MATCH) {
        // Validador fraco não decide `If-Match`; seguir é melhor que `412` falso.
        if !etag.is_weak() && !strong_match(value, etag) {
            return Conditional::PreconditionFailed;
        }
    } else if let Some(value) = headers.get(IF_UNMODIFIED_SINCE)
        && !modified_since(value, last_modified)
    {
        return Conditional::PreconditionFailed;
    }
    if let Some(value) = headers.get(IF_NONE_MATCH) {
        if value.to_str().is_ok_and(|text| text.trim() == "*") {
            return if known {
                if safe {
                    Conditional::NotModified
                } else {
                    Conditional::PreconditionFailed
                }
            } else {
                Conditional::Proceed
            };
        }
        if weak_match(value, etag) {
            return if safe {
                Conditional::NotModified
            } else {
                Conditional::PreconditionFailed
            };
        }
        return Conditional::Proceed;
    }
    if safe
        && let Some(value) = headers.get(IF_MODIFIED_SINCE)
        && !modified_since(value, last_modified)
    {
        return Conditional::NotModified;
    }
    Conditional::Proceed
}

fn weak_match(header: &HeaderValue, etag: &ETag) -> bool {
    let Ok(text) = header.to_str() else {
        return false;
    };
    text.split(',').any(|candidate| {
        let candidate = candidate.trim().trim_start_matches("W/");
        candidate.trim_matches('"') == etag.opaque()
    })
}

fn strong_match(header: &HeaderValue, etag: &ETag) -> bool {
    let Ok(text) = header.to_str() else {
        return false;
    };
    if text.trim() == "*" {
        return true;
    }
    if etag.is_weak() {
        return false;
    }
    text.split(',').any(|candidate| {
        let candidate = candidate.trim();
        !candidate.starts_with("W/") && candidate.trim_matches('"') == etag.opaque()
    })
}

fn modified_since(header: &HeaderValue, last_modified: Option<u64>) -> bool {
    let (Some(last_modified), Ok(text)) = (last_modified, header.to_str()) else {
        return true;
    };
    let Ok(date) = httpdate::parse_http_date(text) else {
        return true;
    };
    let Ok(since_epoch) = date.duration_since(UNIX_EPOCH) else {
        return true;
    };
    since_epoch.as_secs() < last_modified
}

/// Range HTTP simples para assets em memória.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeSpec {
    /// `start-end` inclusivo.
    FromTo(u64, u64),
    /// `start-` até o fim.
    From(u64),
    /// `-suffix` últimos bytes.
    Suffix(u64),
}

/// `None` significa ignorar o header; `Err(())` significa `416`.
pub fn parse_range(value: &str, len: u64) -> Option<Result<RangeSpec, ()>> {
    auy_trace!(public, "route", "route.policy.parse_range", {
        parse_range_inner(value, len)
    })
}

fn parse_range_inner(value: &str, len: u64) -> Option<Result<RangeSpec, ()>> {
    let value = value.trim();
    let rest = value.strip_prefix("bytes=")?;
    if rest.contains(',') {
        return Some(Err(()));
    }
    let (start, end) = rest.split_once('-')?;
    if start.is_empty() {
        let suffix: u64 = end.parse().ok()?;
        if suffix == 0 {
            return Some(Err(()));
        }
        return Some(Ok(RangeSpec::Suffix(suffix.min(len))));
    }
    let start: u64 = start.parse().ok()?;
    if start >= len {
        return Some(Err(()));
    }
    if end.is_empty() {
        return Some(Ok(RangeSpec::From(start)));
    }
    let end: u64 = end.parse().ok()?;
    if end < start {
        return Some(Err(()));
    }
    Some(Ok(RangeSpec::FromTo(start, end.min(len.saturating_sub(1)))))
}

/// Aplica um range a bytes, sem cópia quando possível.
#[must_use]
pub fn apply_range(bytes: &bytes::Bytes, spec: RangeSpec) -> Option<bytes::Bytes> {
    let len = u64::try_from(bytes.len()).ok()?;
    if len == 0 {
        return None;
    }
    let last = len.saturating_sub(1);
    let (start, end) = match spec {
        RangeSpec::FromTo(start, end) => (start, end.min(last)),
        RangeSpec::From(start) => (start, last),
        RangeSpec::Suffix(suffix) => (len.saturating_sub(suffix), last),
    };
    if start > end || end > last {
        return None;
    }
    let start = usize::try_from(start).ok()?;
    let end = usize::try_from(end).ok()?;
    Some(bytes.slice(start..=end))
}
