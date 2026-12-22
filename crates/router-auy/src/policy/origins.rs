#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Validação de origem, CSP e nonce de CSP.

use http::header::ORIGIN;
use http::{HeaderMap, HeaderName, Uri};

use crate::contract::{Csp, OperationId, OriginPolicy};
use crate::error::RouteError;

/// `Origin` permitida para a operação.
///
/// Header ausente mantém o comportamento de sempre. Header presente mas não
/// UTF-8, duplicado ou `null` é negado: nenhuma leitura parcial vira permissão.
#[must_use]
pub fn origin_allowed(
    headers: &HeaderMap,
    origins: OriginPolicy,
    canonical_origin: Option<&str>,
) -> bool {
    let mut values = headers.get_all(ORIGIN).iter();
    let Some(value) = values.next() else {
        return true;
    };
    let Ok(origin) = value.to_str() else {
        return false;
    };
    if values.next().is_some() {
        return false;
    }
    if origin == "null" {
        return false;
    }
    if origins.allowed().is_empty() {
        return canonical_origin.is_some_and(|canonical| canonical == origin);
    }
    origins.allows(origin)
}

pub fn ancestors(origins: OriginPolicy) -> String {
    if origins.exposed().is_empty() {
        "'none'".to_owned()
    } else {
        origins.exposed().join(" ")
    }
}

pub fn validate_csp(op: OperationId, csp: Csp) -> Result<(), RouteError> {
    for (name, sources) in csp.directives() {
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "diretiva CSP inválida",
            });
        }
        if *name == "frame-ancestors" {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "frame-ancestors vem de OriginPolicy::exposed",
            });
        }
        for source in *sources {
            if source.is_empty()
                || source
                    .bytes()
                    .any(|byte| byte < 0x20 || byte == 0x7f || byte == b';')
            {
                return Err(RouteError::PolicyMismatch {
                    op,
                    reason: "fonte CSP inválida",
                });
            }
        }
    }
    Ok(())
}

pub fn validate_origins(op: OperationId, origins: OriginPolicy) -> Result<(), RouteError> {
    for origin in origins.allowed().iter().chain(origins.exposed()) {
        validate_origin(op, origin)?;
    }
    for name in origins.readable() {
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "header CORS legível inválido",
            });
        }
    }
    for name in origins.allowed_headers() {
        if HeaderName::from_bytes(name.as_bytes()).is_err() {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "header CORS permitido inválido",
            });
        }
    }
    Ok(())
}

fn validate_origin(op: OperationId, origin: &str) -> Result<(), RouteError> {
    let parsed: Uri = origin.parse().map_err(|_| RouteError::PolicyMismatch {
        op,
        reason: "origem inválida",
    })?;
    let Some(scheme) = parsed.scheme_str() else {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "origem sem esquema",
        });
    };
    let Some(authority) = parsed.authority() else {
        return Err(RouteError::PolicyMismatch {
            op,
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
            op,
            reason: "origem precisa ser absoluta, sem curinga e https",
        })
    }
}

pub fn valid_nonce(nonce: &str) -> bool {
    !nonce.is_empty()
        && nonce.len() <= 128
        && nonce.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'-' | b'_' | b'=')
        })
}
