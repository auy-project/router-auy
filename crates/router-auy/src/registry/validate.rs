#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Validação cruzada entre especificação e política de resposta.

use http::Method;

use commons_auy::auy_trace_result;

use crate::contract::LONG_CACHE_THRESHOLD_SECS;
use crate::contract::{AuthRequirement, EffectClass, MethodProperties, OperationId, Visibility};
use crate::error::RouteError;

use super::RouteEntry;

/// Regras cruzadas que só o par (spec, política) revela.
///
/// Ponto único de validação cruzada: `Routes::finish` chama por entrada.
pub fn validate_entry(entry: &RouteEntry) -> Result<(), RouteError> {
    auy_trace_result!(internal, "route", "route.registry.validate_entry", {
        validate_entry_inner(entry)
    })
}

fn validate_entry_inner(entry: &RouteEntry) -> Result<(), RouteError> {
    let op = entry.op();
    let cache = entry.policy().cache();
    let cookie = entry.policy().cookie();
    let safe = MethodProperties::of(entry.method()).safe;
    if safe && entry.effect() != EffectClass::ReadOnly {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "método seguro não pode ter efeito mutante",
        });
    }
    if matches!(cache.visibility, Visibility::Public)
        && (entry.auth() == AuthRequirement::Authenticated || !cookie.is_none())
    {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "resposta pública não pode ser autenticada nem carregar cookie",
        });
    }
    if matches!(cache.visibility, Visibility::Public)
        && cache.max_age.is_none()
        && cache.s_maxage.is_none()
        && cache.last_modified.is_none()
    {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "resposta pública exige prazo ou Last-Modified",
        });
    }
    let long_cache = cache.immutable
        || cache
            .max_age
            .is_some_and(|age| age.as_secs() > LONG_CACHE_THRESHOLD_SECS);
    if long_cache && cache.cache_version.is_none() {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "cache longo exige AssetVersion canônico",
        });
    }
    if cache.immutable && cache.max_age.is_none() {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "cache imutável exige max-age",
        });
    }
    if entry.head_static() && !entry.policy().handler_cache() && !entry.policy().has_validator() {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "HEAD estático exige ETag ou Last-Modified",
        });
    }
    if entry.speculation_rules().is_some() && entry.auth() == AuthRequirement::Authenticated {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "Speculation Rules não vale em operação autenticada",
        });
    }
    if let Some(path) = entry.speculation_rules()
        && (!path.starts_with('/') || path.starts_with("//") || path.contains(['?', '#']))
    {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "Speculation Rules exige caminho interno",
        });
    }
    validate_preloads(op, entry)?;
    if entry.indexable() && *entry.method() != Method::GET {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "sitemap só projeta operações GET",
        });
    }
    validate_csrf(entry)
}

fn validate_csrf(entry: &RouteEntry) -> Result<(), RouteError> {
    let op = entry.op();
    let Some(reason) = entry.csrf().reason() else {
        return Ok(());
    };
    if reason.trim().is_empty() {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "isenção de CSRF sem motivo",
        });
    }
    if entry.csrf().is_exempt() && entry.origins().allowed().is_empty() {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "isenção de CSRF exige allowlist de origem",
        });
    }
    if !entry.policy().cookie().is_none() {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "isenção de CSRF não vale com cookie de sessão",
        });
    }
    if (entry.csrf().is_capability() || entry.csrf().is_stateless())
        && entry.auth() != AuthRequirement::Public
    {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "rota sem sessão exige auth public",
        });
    }
    Ok(())
}

fn validate_preloads(op: OperationId, entry: &RouteEntry) -> Result<(), RouteError> {
    for path in entry.preload() {
        let (base, query) = path.split_once('?').unwrap_or((path, ""));
        let version = query.strip_prefix("v=");
        let valid_version = version.is_some_and(|value| {
            value.len() == 12 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        if !base.starts_with('/')
            || base.starts_with("//")
            || path.contains('#')
            || (!query.is_empty() && !valid_version)
        {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "preload exige caminho interno e ?v=<hash>",
            });
        }
    }
    Ok(())
}
