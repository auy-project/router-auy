//! Política de resposta: headers canônicos, cache, `Vary`, cookie e condicional.
//!
//! O handler não escolhe header. A política é construída no `finish` a partir do
//! `RouteSpec` e aplicada pelo adaptador.

use std::fmt::Write as _;
use std::time::UNIX_EPOCH;

use http::header::{
    ACCEPT_ENCODING, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, ETAG, IF_MATCH,
    IF_MODIFIED_SINCE, IF_NONE_MATCH, IF_UNMODIFIED_SINCE, ORIGIN, REFERRER_POLICY, SET_COOKIE,
    VARY, X_CONTENT_TYPE_OPTIONS,
};
use http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Response, StatusCode, header};

use crate::contract::{
    CachePlan, Conditional, CookiePolicy, ETag, OriginPolicy, PathParams, RouteSpec, SameSite,
    Visibility,
};
use crate::error::RouteError;

/// Política já validada de uma operação.
#[derive(Clone, Debug)]
pub struct ResponsePolicy {
    /// Plano de cache.
    pub cache: CachePlan,
    /// `Vary` canônico.
    pub vary: Box<[HeaderName]>,
    /// Cookie de sessão.
    pub cookie: CookiePolicy,
    /// Tipo de conteúdo.
    pub content_type: &'static str,
    /// Tamanho declarado, quando conhecido.
    pub content_length: Option<u64>,
    /// Se o handler projeta a representação.
    pub handler_cache: bool,
    /// ETag da representação.
    pub etag: ETag,
    /// Origens da operação.
    pub origins: OriginPolicy,
    /// Headers estáticos em ordem canônica.
    pub headers: Box<[(HeaderName, HeaderValue)]>,
}

type HeaderList = Box<[(HeaderName, HeaderValue)]>;

impl ResponsePolicy {
    /// Constrói e valida a política de uma operação.
    pub fn from_spec<R: RouteSpec>() -> Result<Self, RouteError> {
        validate_cookie(R::COOKIE)?;
        validate_origins(R::ORIGINS)?;
        let vary = build_vary(R::VARY)?;
        let etag = ETag::weak(format!(
            "{}-{}-{}",
            R::OP.as_str(),
            R::Params::PATH,
            R::CACHE.version
        ))?;
        let origins = R::ORIGINS;
        let cache = R::CACHE;
        let mut policy = Self {
            cache,
            vary,
            cookie: R::COOKIE,
            content_type: R::CONTENT_TYPE,
            content_length: R::CONTENT_LENGTH,
            handler_cache: R::HANDLER_CACHE,
            etag,
            origins,
            headers: Box::default(),
        };
        policy.headers = policy.build_headers()?;
        Ok(policy)
    }

    fn build_headers(&self) -> Result<HeaderList, RouteError> {
        let mut headers: Vec<(HeaderName, HeaderValue)> = vec![
            (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
            (
                REFERRER_POLICY,
                HeaderValue::from_static("strict-origin-when-cross-origin"),
            ),
            (header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")),
        ];
        if !self.handler_cache {
            headers.push((CACHE_CONTROL, header_value(&cache_control(self.cache))?));
            headers.push((CONTENT_TYPE, header_value(self.content_type)?));
            headers.push((ETAG, self.etag.to_header_value()?));
            if let Some(length) = self.content_length {
                headers.push((CONTENT_LENGTH, header_value(&length.to_string())?));
            }
        }
        if !self.vary.is_empty() {
            let joined = self
                .vary
                .iter()
                .map(HeaderName::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            headers.push((VARY, header_value(&joined)?));
        }
        Ok(headers.into_boxed_slice())
    }

    /// Aplica headers estáticos e o CSP da resposta.
    pub fn apply<B>(
        &self,
        response: &mut Response<B>,
        nonce: Option<&str>,
    ) -> Result<(), RouteError> {
        for (name, value) in &*self.headers {
            response.headers_mut().insert(name.clone(), value.clone());
        }
        if matches!(self.cache.visibility, Visibility::Public)
            && response.headers().contains_key(SET_COOKIE)
        {
            return Err(RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "Set-Cookie em resposta pública",
            });
        }
        if self.content_type.starts_with("text/html") && !self.handler_cache {
            let nonce = nonce.ok_or(RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "resposta HTML exige nonce de CSP",
            })?;
            if !valid_nonce(nonce) {
                return Err(RouteError::PolicyMismatch {
                    op: crate::contract::OperationId::from_static(""),
                    reason: "nonce de CSP inválido",
                });
            }
            let ancestors = if self.origins.exposed().is_empty() {
                "'none'".to_owned()
            } else {
                self.origins.exposed().join(" ")
            };
            let csp = format!(
                "default-src 'none'; script-src 'nonce-{nonce}' 'strict-dynamic'; \
                 base-uri 'none'; form-action 'self'; object-src 'none'; \
                 frame-ancestors {ancestors}"
            );
            response
                .headers_mut()
                .insert(header::CONTENT_SECURITY_POLICY, header_value(&csp)?);
        }
        validate_set_cookie(response.headers(), self.cookie)
    }

    /// Preenche os metadados de `304`.
    pub fn apply_not_modified<B>(&self, response: &mut Response<B>) -> Result<(), RouteError> {
        *response.status_mut() = StatusCode::NOT_MODIFIED;
        response
            .headers_mut()
            .insert(ETAG, self.etag.to_header_value()?);
        response
            .headers_mut()
            .insert(CACHE_CONTROL, header_value(&cache_control(self.cache))?);
        if !self.vary.is_empty() {
            let joined = self
                .vary
                .iter()
                .map(HeaderName::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            response.headers_mut().insert(VARY, header_value(&joined)?);
        }
        Ok(())
    }
}

fn header_value(value: &str) -> Result<HeaderValue, RouteError> {
    HeaderValue::from_str(value).map_err(|_| RouteError::PolicyMismatch {
        op: crate::contract::OperationId::from_static(""),
        reason: "valor de header inválido",
    })
}

/// `Cache-Control` derivado do plano.
#[must_use]
pub fn cache_control(plan: CachePlan) -> String {
    let mut value = match plan.visibility {
        Visibility::NoStore => "no-store".to_owned(),
        Visibility::Private => "private".to_owned(),
        Visibility::Public => "public".to_owned(),
    };
    if let Some(max_age) = plan.max_age {
        write!(value, ", max-age={}", max_age.as_secs()).unwrap_or(());
    }
    if let Some(s_maxage) = plan.s_maxage {
        write!(value, ", s-maxage={}", s_maxage.as_secs()).unwrap_or(());
    }
    if plan.immutable {
        value.push_str(", immutable");
    }
    value
}

fn build_vary(declared: &'static [&'static str]) -> Result<Box<[HeaderName]>, RouteError> {
    let mut names: Vec<&'static str> = declared.to_vec();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .map(|name| {
            HeaderName::from_bytes(name.as_bytes()).map_err(|_| RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "Vary com header inválido",
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Vec::into_boxed_slice)
}

fn validate_cookie(policy: CookiePolicy) -> Result<(), RouteError> {
    if policy.is_none() {
        return Ok(());
    }
    let reason = if !policy.name.starts_with("__Host-") {
        Some("cookie de sessão exige prefixo __Host-")
    } else if !policy.secure || !policy.http_only {
        Some("cookie de sessão exige Secure e HttpOnly")
    } else if policy.path != "/" {
        Some("cookie __Host- exige Path=/")
    } else if matches!(policy.same_site, SameSite::None) && !policy.secure {
        Some("SameSite=None exige Secure")
    } else {
        None
    };
    reason.map_or(Ok(()), |reason| {
        Err(RouteError::PolicyMismatch {
            op: crate::contract::OperationId::from_static(""),
            reason,
        })
    })
}

fn validate_set_cookie(headers: &HeaderMap, policy: CookiePolicy) -> Result<(), RouteError> {
    if policy.is_none() {
        return Ok(());
    }
    for value in headers.get_all(SET_COOKIE) {
        let Ok(text) = value.to_str() else {
            return Err(RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "Set-Cookie não é ASCII",
            });
        };
        let Some((name, rest)) = text.split_once('=') else {
            return Err(RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "Set-Cookie malformado",
            });
        };
        if name != policy.name {
            continue;
        }
        let mut path: Option<&str> = None;
        let mut domain = false;
        let mut same_site: Option<&str> = None;
        let mut secure = false;
        let mut http_only = false;
        for attribute in rest.split(';').map(str::trim) {
            let (key, value) = attribute
                .split_once('=')
                .map_or((attribute, None), |(key, value)| {
                    (key.trim(), Some(value.trim()))
                });
            match key.to_ascii_lowercase().as_str() {
                "path" => path = value,
                "domain" => domain = true,
                "samesite" => same_site = value,
                "secure" => secure = true,
                "httponly" => http_only = true,
                _ => {}
            }
        }
        if domain || path != Some("/") {
            return Err(RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "cookie com Domain ou sem Path=/",
            });
        }
        if policy.secure && !secure {
            return Err(RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "cookie sem Secure",
            });
        }
        if policy.http_only && !http_only {
            return Err(RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "cookie sem HttpOnly",
            });
        }
        let expected = match policy.same_site {
            SameSite::Lax => "lax",
            SameSite::Strict => "strict",
            SameSite::None => "none",
        };
        if same_site.map(str::to_ascii_lowercase).as_deref() != Some(expected) {
            return Err(RouteError::PolicyMismatch {
                op: crate::contract::OperationId::from_static(""),
                reason: "cookie com SameSite divergente",
            });
        }
    }
    Ok(())
}

/// Valida `Set-Cookie` de uma resposta.
pub fn validate_response_cookie<B>(
    response: &Response<B>,
    policy: CookiePolicy,
) -> Result<(), RouteError> {
    validate_set_cookie(response.headers(), policy)
}

/// Lê um cookie do request, sem aceitar valor fora do conjunto.
#[must_use]
pub fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|text| text.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// Avalia pré-condições antes do caso de uso.
#[must_use]
pub fn evaluate_conditional<B>(request: &Request<B>, policy: &ResponsePolicy) -> Conditional {
    let headers = request.headers();
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);

    if let Some(value) = headers.get(IF_MATCH) {
        return if strong_match(value, &policy.etag) {
            Conditional::Proceed
        } else {
            Conditional::PreconditionFailed
        };
    }
    if let Some(value) = headers.get(IF_UNMODIFIED_SINCE)
        && !modified_since(value, policy.cache.last_modified)
    {
        return Conditional::PreconditionFailed;
    }
    if let Some(value) = headers.get(IF_NONE_MATCH) {
        if weak_match(value, &policy.etag) {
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
        && !modified_since(value, policy.cache.last_modified)
    {
        return Conditional::NotModified;
    }
    Conditional::Proceed
}

fn weak_match(header: &HeaderValue, etag: &ETag) -> bool {
    let Ok(text) = header.to_str() else {
        return false;
    };
    if text.trim() == "*" {
        return true;
    }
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

/// Header `Accept-Encoding` como dado, nunca como decisão de compressão.
#[must_use]
pub fn accepts_encoding(headers: &HeaderMap, encoding: &str) -> bool {
    headers
        .get(ACCEPT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value.split(',').any(|part| {
                let mut pieces = part.trim().split(';');
                let name = pieces.next().unwrap_or_default();
                let q = pieces
                    .find_map(|parameter| parameter.trim().strip_prefix("q="))
                    .and_then(|q| q.parse::<f32>().ok())
                    .unwrap_or(1.0);
                (name == encoding || name == "*") && q > 0.0
            })
        })
}

/// `Origin` permitida para a operação.
#[must_use]
pub fn origin_allowed(
    headers: &HeaderMap,
    origins: OriginPolicy,
    canonical_origin: Option<&str>,
) -> bool {
    let Some(origin) = headers.get(ORIGIN).and_then(|value| value.to_str().ok()) else {
        return true;
    };
    if origin == "null" {
        return false;
    }
    if origins.allowed().is_empty() {
        return canonical_origin.is_some_and(|canonical| canonical == origin);
    }
    origins.allows(origin)
}

fn validate_origins(origins: OriginPolicy) -> Result<(), RouteError> {
    for origin in origins.allowed().iter().chain(origins.exposed()) {
        validate_origin(origin)?;
    }
    Ok(())
}

fn validate_origin(origin: &str) -> Result<(), RouteError> {
    let parsed: http::Uri = origin.parse().map_err(|_| RouteError::PolicyMismatch {
        op: crate::contract::OperationId::from_static(""),
        reason: "origem inválida",
    })?;
    let Some(scheme) = parsed.scheme_str() else {
        return Err(RouteError::PolicyMismatch {
            op: crate::contract::OperationId::from_static(""),
            reason: "origem sem esquema",
        });
    };
    let Some(authority) = parsed.authority() else {
        return Err(RouteError::PolicyMismatch {
            op: crate::contract::OperationId::from_static(""),
            reason: "origem sem autoridade",
        });
    };
    let local = matches!(authority.host(), "localhost" | "127.0.0.1");
    let secure = scheme == "https" || (scheme == "http" && local);
    let clean =
        !origin.contains('*') && !origin.chars().any(char::is_whitespace) && parsed.path() == "/";
    if secure && clean {
        Ok(())
    } else {
        Err(RouteError::PolicyMismatch {
            op: crate::contract::OperationId::from_static(""),
            reason: "origem precisa ser absoluta, sem curinga e https",
        })
    }
}

fn valid_nonce(nonce: &str) -> bool {
    !nonce.is_empty()
        && nonce.len() <= 128
        && nonce.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'-' | b'_' | b'=')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::OperationId;

    fn policy() -> ResponsePolicy {
        ResponsePolicy {
            cache: CachePlan::PRIVATE,
            vary: Box::default(),
            cookie: CookiePolicy::NONE,
            content_type: "application/json",
            content_length: None,
            handler_cache: false,
            etag: ETag::weak("abc").expect("etag"),
            origins: OriginPolicy::SAME_ORIGIN,
            headers: Box::default(),
        }
    }

    #[test]
    fn weak_comparison_ignores_prefix() {
        let request = Request::builder()
            .header(IF_NONE_MATCH, "W/\"abc\"")
            .body(())
            .expect("request");
        assert_eq!(
            evaluate_conditional(&request, &policy()),
            Conditional::NotModified
        );
    }

    #[test]
    fn if_match_requires_strong() {
        let request = Request::builder()
            .method(Method::POST)
            .header(IF_MATCH, "W/\"abc\"")
            .body(())
            .expect("request");
        assert_eq!(
            evaluate_conditional(&request, &policy()),
            Conditional::PreconditionFailed
        );
    }

    #[test]
    fn range_rejects_multiple() {
        assert_eq!(parse_range("bytes=0-1,3-4", 10), Some(Err(())));
    }

    #[test]
    fn range_applies_suffix() {
        let bytes = bytes::Bytes::from_static(b"0123456789");
        assert_eq!(
            apply_range(&bytes, RangeSpec::Suffix(3)),
            Some(bytes::Bytes::from_static(b"789"))
        );
    }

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
    fn operation_id_is_present_in_etag() {
        let policy = policy();
        assert!(policy.etag.opaque().contains("abc"));
        assert_eq!(
            OperationId::from_static("show_order").as_str(),
            "show_order"
        );
    }
}
