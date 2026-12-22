#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Pré-condições HTTP e ranges simples para assets em memória.

use std::time::UNIX_EPOCH;

use commons_auy::auy_trace;

use http::header::{
    IF_MATCH, IF_MODIFIED_SINCE, IF_NONE_MATCH, IF_RANGE, IF_UNMODIFIED_SINCE, RANGE,
};
use http::{HeaderMap, HeaderValue, Method, Request};

use super::headers::ResponsePolicy;
use crate::contract::{Conditional, ETag};
use crate::error::RouteError;

/// Avalia pré-condições antes do caso de uso.
///
/// Sem validador não há decisão condicional: `If-Match`, `If-None-Match` e
/// `If-Modified-Since` são ignorados, porque não existe representação corrente
/// para comparar. `If-None-Match: *` também segue adiante: a existência do
/// recurso só o caso de uso conhece, e um `304` inventado esconderia o `404`.
/// Para uma representação cuja existência já é conhecida, use
/// [`evaluate_conditional_representation`]: lá `If-None-Match: *` decide
/// `304`/`412`.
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

/// Avalia pré-condições para uma representação cuja existência é conhecida.
///
/// `If-None-Match: *` decide `304`/`412`; o validador pode ser de storage,
/// banco ou asset — a regra HTTP é a mesma.
pub fn evaluate_conditional_representation(
    method: &Method,
    headers: &HeaderMap,
    etag: &ETag,
    last_modified: Option<u64>,
) -> Conditional {
    auy_trace!(public, "route", "route.policy.evaluate_conditional", {
        evaluate_conditional_parts(method, headers, Some(etag), last_modified, true)
    })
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

/// Intervalo inclusivo de bytes de uma representação conhecida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    start: u64,
    end: u64,
}

impl ByteRange {
    /// Constrói um intervalo inclusivo válido.
    #[must_use]
    pub const fn new(start: u64, end: u64) -> Option<Self> {
        if start <= end {
            Some(Self { start, end })
        } else {
            None
        }
    }

    /// Primeiro byte (inclusivo).
    #[must_use]
    pub const fn start(self) -> u64 {
        self.start
    }

    /// Último byte (inclusivo).
    #[must_use]
    pub const fn end(self) -> u64 {
        self.end
    }

    /// Quantidade de bytes do intervalo.
    #[must_use]
    pub const fn byte_len(self) -> u64 {
        self.end.saturating_sub(self.start).saturating_add(1)
    }

    /// `Content-Range: bytes inicio-fim/total`.
    pub fn content_range(self, total: u64) -> Result<HeaderValue, RouteError> {
        HeaderValue::from_str(&format!("bytes {}-{}/{}", self.start, self.end, total)).map_err(
            |_| RouteError::InvalidRequest {
                reason: "content-range inválido",
            },
        )
    }
}

/// Decisão de `Range` para uma representação de tamanho conhecido.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeDecision {
    /// Representação completa (`200`).
    Full,
    /// Uma única faixa (`206`).
    Partial(ByteRange),
    /// `416` com `Content-Range: bytes */total`.
    Unsatisfiable,
}

/// Avalia `Range` e `If-Range` contra o `ETag` forte da representação.
///
/// Multi-faixa é ignorada (`Full`), como no asset do router; `If-Range` que
/// não casa devolve a representação completa; faixa inválida ou fora devolve
/// [`RangeDecision::Unsatisfiable`].
pub fn evaluate_range(headers: &HeaderMap, etag: &ETag, length: u64) -> RangeDecision {
    auy_trace!(public, "route", "route.policy.evaluate_range", {
        evaluate_range_inner(headers, etag, length)
    })
}

fn evaluate_range_inner(headers: &HeaderMap, etag: &ETag, length: u64) -> RangeDecision {
    let Some(value) = headers.get(RANGE) else {
        return RangeDecision::Full;
    };
    if value.to_str().is_ok_and(|text| text.contains(',')) {
        return RangeDecision::Full;
    }
    if !if_range_matches(headers, etag) {
        return RangeDecision::Full;
    }
    if length == 0 {
        return RangeDecision::Unsatisfiable;
    }
    let Ok(text) = value.to_str() else {
        return RangeDecision::Full;
    };
    match parse_range(text, length) {
        Some(Ok(RangeSpec::FromTo(start, end))) => {
            ByteRange::new(start, end).map_or(RangeDecision::Unsatisfiable, RangeDecision::Partial)
        }
        Some(Ok(RangeSpec::From(start))) => ByteRange::new(start, length.saturating_sub(1))
            .map_or(RangeDecision::Unsatisfiable, RangeDecision::Partial),
        Some(Ok(RangeSpec::Suffix(suffix))) => {
            ByteRange::new(length.saturating_sub(suffix), length.saturating_sub(1))
                .map_or(RangeDecision::Unsatisfiable, RangeDecision::Partial)
        }
        Some(Err(())) => RangeDecision::Unsatisfiable,
        None => RangeDecision::Full,
    }
}

fn if_range_matches(headers: &HeaderMap, etag: &ETag) -> bool {
    headers.get(IF_RANGE).is_none_or(|value| {
        value
            .to_str()
            .is_ok_and(|text| text.trim().trim_matches('"') == etag.opaque())
    })
}

/// `Content-Range` de `416` (`bytes */total`).
pub fn unsatisfiable_content_range(total: u64) -> Result<HeaderValue, RouteError> {
    HeaderValue::from_str(&format!("bytes */{total}")).map_err(|_| RouteError::InvalidRequest {
        reason: "content-range inválido",
    })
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
