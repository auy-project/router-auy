#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Validação de cookie de sessão e de `Set-Cookie`, leitura de `Cookie`.

use commons_auy::auy_trace_result;

use http::header::{COOKIE, SET_COOKIE};
use http::{HeaderMap, Response};

use crate::contract::{CookiePolicy, OperationId, SameSite};
use crate::error::RouteError;

pub fn validate_cookie(op: OperationId, policy: CookiePolicy) -> Result<(), RouteError> {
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
        Err(RouteError::PolicyMismatch { op, reason })
    })
}

/// Fiscaliza todo `Set-Cookie` da resposta contra a política declarada.
///
/// Sem política de cookie, nenhum `Set-Cookie` é aceito: cookie escolhido pelo
/// handler é exatamente o que o invariante `route.cookie.scoped` proíbe.
pub fn validate_set_cookie(
    headers: &HeaderMap,
    policy: CookiePolicy,
    op: OperationId,
) -> Result<(), RouteError> {
    if policy.is_none() {
        if headers.contains_key(SET_COOKIE) {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "Set-Cookie sem cookie declarado",
            });
        }
        return Ok(());
    }
    for value in headers.get_all(SET_COOKIE) {
        let Ok(text) = value.to_str() else {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "Set-Cookie não é ASCII",
            });
        };
        let Some((name, rest)) = text.split_once('=') else {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "Set-Cookie malformado",
            });
        };
        if name.trim() != policy.name {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie fora da política declarada",
            });
        }
        let mut path: Option<&str> = None;
        let mut domain = false;
        let mut same_site: Option<&str> = None;
        let mut secure = false;
        let mut http_only = false;
        let mut persistent = false;
        for attribute in rest.split(';').map(str::trim) {
            let (key, value) = attribute
                .split_once('=')
                .map_or((attribute, None), |(key, value)| {
                    (key.trim(), Some(value.trim()))
                });
            if key.eq_ignore_ascii_case("path") {
                path = value;
            } else if key.eq_ignore_ascii_case("domain") {
                domain = true;
            } else if key.eq_ignore_ascii_case("samesite") {
                same_site = value;
            } else if key.eq_ignore_ascii_case("secure") {
                secure = true;
            } else if key.eq_ignore_ascii_case("httponly") {
                http_only = true;
            } else if key.eq_ignore_ascii_case("expires") || key.eq_ignore_ascii_case("max-age") {
                persistent = true;
            }
        }
        if domain || path != Some("/") {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie com Domain ou sem Path=/",
            });
        }
        if persistent {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie de sessão com Expires/Max-Age",
            });
        }
        if policy.secure && !secure {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie sem Secure",
            });
        }
        if policy.http_only && !http_only {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie sem HttpOnly",
            });
        }
        let expected = match policy.same_site {
            SameSite::Lax => "lax",
            SameSite::Strict => "strict",
            SameSite::None => "none",
        };
        if !same_site.is_some_and(|value| value.eq_ignore_ascii_case(expected)) {
            return Err(RouteError::PolicyMismatch {
                op,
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
    op: OperationId,
) -> Result<(), RouteError> {
    auy_trace_result!(public, "route", "route.policy.validate_response_cookie", {
        validate_set_cookie(response.headers(), policy, op)
    })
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
