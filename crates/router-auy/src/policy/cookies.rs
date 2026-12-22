#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Validação de cookies declarados e de `Set-Cookie`, leitura de `Cookie`.

use std::time::Duration;

use commons_auy::auy_trace_result;

use http::header::{COOKIE, SET_COOKIE};
use http::{HeaderMap, Response};

use crate::contract::{CookiePolicy, OperationId, SameSite};
use crate::error::RouteError;

/// Valida a política de um cookie declarado no boot.
pub fn validate_cookie(op: OperationId, policy: CookiePolicy) -> Result<(), RouteError> {
    if policy.is_none() {
        return Ok(());
    }
    let reason = if !policy.name.starts_with("__Host-") {
        Some("cookie declarado exige prefixo __Host-")
    } else if !policy.secure || !policy.http_only {
        Some("cookie declarado exige Secure e HttpOnly")
    } else if policy.path != "/" {
        Some("cookie __Host- exige Path=/")
    } else if policy.max_age.is_some_and(|age| age.is_zero()) {
        Some("cookie declarado exige prazo positivo")
    } else if matches!(policy.same_site, SameSite::None) && !policy.secure {
        Some("SameSite=None exige Secure")
    } else {
        None
    };
    reason.map_or(Ok(()), |reason| {
        Err(RouteError::PolicyMismatch { op, reason })
    })
}

/// Valida a união `COOKIE` + `COOKIES` e recusa nomes duplicados.
pub fn validate_cookie_policies(
    op: OperationId,
    policy: CookiePolicy,
    extra: &[CookiePolicy],
) -> Result<(), RouteError> {
    validate_cookie(op, policy)?;
    for (index, cookie) in extra.iter().enumerate() {
        if cookie.is_none() {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie adicional vazio",
            });
        }
        validate_cookie(op, *cookie)?;
        let duplicate = (!policy.is_none() && cookie.name == policy.name)
            || extra
                .iter()
                .take(index)
                .any(|other| other.name == cookie.name);
        if duplicate {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie declarado duas vezes",
            });
        }
    }
    Ok(())
}

/// Fiscaliza todo `Set-Cookie` da resposta contra `COOKIE` + `COOKIES`.
///
/// Sem política declarada, nenhum `Set-Cookie` é aceito: cookie escolhido pelo
/// handler é exatamente o que o invariante `route.cookie.scoped` proíbe.
pub fn validate_set_cookie(
    headers: &HeaderMap,
    policy: CookiePolicy,
    extra: &[CookiePolicy],
    op: OperationId,
) -> Result<(), RouteError> {
    let any_declared = !policy.is_none() || !extra.is_empty();
    if !any_declared {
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
        let name = name.trim();
        let Some(declared) = core::iter::once(policy)
            .chain(extra.iter().copied())
            .find(|candidate| !candidate.is_none() && candidate.name == name)
        else {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie fora da política declarada",
            });
        };
        validate_attributes(op, declared, rest)?;
    }
    Ok(())
}

fn validate_attributes(
    op: OperationId,
    declared: CookiePolicy,
    attributes: &str,
) -> Result<(), RouteError> {
    let mut path: Option<&str> = None;
    let mut has_domain = false;
    let mut same_site: Option<&str> = None;
    let mut secure = false;
    let mut http_only = false;
    let mut expires = false;
    let mut max_age: Option<u64> = None;
    for attribute in attributes.split(';').map(str::trim) {
        let (key, value) = attribute
            .split_once('=')
            .map_or((attribute, None), |(key, value)| {
                (key.trim(), Some(value.trim()))
            });
        if key.eq_ignore_ascii_case("path") {
            path = value;
        } else if key.eq_ignore_ascii_case("domain") {
            has_domain = true;
        } else if key.eq_ignore_ascii_case("samesite") {
            same_site = value;
        } else if key.eq_ignore_ascii_case("secure") {
            secure = true;
        } else if key.eq_ignore_ascii_case("httponly") {
            http_only = true;
        } else if key.eq_ignore_ascii_case("expires") {
            expires = true;
        } else if key.eq_ignore_ascii_case("max-age") {
            let seconds = value.and_then(|value| value.parse::<u64>().ok()).ok_or(
                RouteError::PolicyMismatch {
                    op,
                    reason: "Max-Age inválido",
                },
            )?;
            max_age = Some(seconds);
        }
    }
    if has_domain || path != Some(declared.path) {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "cookie com Domain ou Path divergente",
        });
    }
    if let Some(limit) = declared.max_age {
        match max_age {
            Some(0) => {}
            Some(seconds) if Duration::from_secs(seconds) <= limit => {}
            Some(_) => {
                return Err(RouteError::PolicyMismatch {
                    op,
                    reason: "cookie além do prazo declarado",
                });
            }
            None => {
                return Err(RouteError::PolicyMismatch {
                    op,
                    reason: "cookie transitório exige Max-Age",
                });
            }
        }
    } else {
        if expires && max_age != Some(0) {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie de sessão com Expires",
            });
        }
        if max_age.is_some_and(|seconds| seconds != 0) {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "cookie de sessão com Max-Age",
            });
        }
    }
    if declared.secure && !secure {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "cookie sem Secure",
        });
    }
    if declared.http_only && !http_only {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "cookie sem HttpOnly",
        });
    }
    let expected = match declared.same_site {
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
    Ok(())
}

/// Valida `Set-Cookie` de uma resposta contra uma única política.
pub fn validate_response_cookie<B>(
    response: &Response<B>,
    policy: CookiePolicy,
    op: OperationId,
) -> Result<(), RouteError> {
    auy_trace_result!(public, "route", "route.policy.validate_response_cookie", {
        validate_set_cookie(response.headers(), policy, &[], op)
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
