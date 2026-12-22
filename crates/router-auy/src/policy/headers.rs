#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Headers de segurança e auxiliares de cache usados pela política de resposta.

use std::fmt::Write as _;

use http::{HeaderName, HeaderValue, header};

use crate::contract::{
    CachePlan, CrossOriginResourcePolicy, OperationId, ReferrerPolicy, Visibility,
};
use crate::error::RouteError;

/// Headers de segurança aplicados às respostas do app.
///
/// São política do app, não da operação: valem também para 404 e 405.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "configuração com opções independentes, não estado"
)]
pub struct SecurityHeaders {
    corp: Option<CrossOriginResourcePolicy>,
    coop: bool,
    permissions: bool,
    hsts: bool,
    include_subdomains: bool,
}

impl SecurityHeaders {
    /// Nenhum header extra.
    pub const NONE: Self = Self {
        corp: None,
        coop: false,
        permissions: false,
        hsts: false,
        include_subdomains: false,
    };

    /// Preset moderno.
    ///
    /// - `Cross-Origin-Resource-Policy` `same-origin` em toda resposta;
    /// - `Cross-Origin-Opener-Policy` `same-origin` e `Permissions-Policy`
    ///   fechada só em documentos `text/html`, porque são headers de documento;
    /// - `Strict-Transport-Security` de dois anos quando a origem canônica é
    ///   `https`, sem `includeSubDomains` por default.
    pub const MODERN: Self = Self {
        corp: Some(CrossOriginResourcePolicy::SameOrigin),
        coop: true,
        permissions: true,
        hsts: true,
        include_subdomains: false,
    };

    /// Liga ou desliga os headers cross-origin (`CORP` e `COOP`).
    #[must_use]
    pub const fn cross_origin(mut self, on: bool) -> Self {
        if on {
            self.corp = Some(CrossOriginResourcePolicy::SameOrigin);
            self.coop = true;
        } else {
            self.corp = None;
            self.coop = false;
        }
        self
    }

    /// Define a `Cross-Origin-Resource-Policy` do app.
    ///
    /// Use `CrossOrigin` em host isolado de conteúdo de usuário que precisa ser
    /// embutido pelo app; o `COOP` continua sendo controlado à parte.
    #[must_use]
    pub const fn cross_origin_resource_policy(mut self, policy: CrossOriginResourcePolicy) -> Self {
        self.corp = Some(policy);
        self
    }

    /// Liga ou desliga o `Cross-Origin-Opener-Policy` de documentos.
    #[must_use]
    pub const fn cross_origin_opener_policy(mut self, on: bool) -> Self {
        self.coop = on;
        self
    }

    /// Liga ou desliga a `Permissions-Policy`.
    #[must_use]
    pub const fn permissions_policy(mut self, on: bool) -> Self {
        self.permissions = on;
        self
    }

    /// Liga ou desliga o HSTS (só é emitido em origem `https`).
    #[must_use]
    pub const fn hsts(mut self, on: bool) -> Self {
        self.hsts = on;
        self
    }

    /// Inclui subdomínios no HSTS.
    ///
    /// É um compromisso de dois anos sobre todos os subdomínios do host: só
    /// ligue em domínio próprio.
    #[must_use]
    pub const fn include_subdomains(mut self, on: bool) -> Self {
        self.include_subdomains = on;
        self
    }

    /// Headers prontos, dada a origem canônica do app.
    #[must_use]
    pub fn to_headers(self, canonical_origin: Option<&str>) -> SecurityValues {
        let mut always = Vec::new();
        let mut documents = Vec::new();
        if let Some(corp) = self.corp {
            always.push((
                HeaderName::from_static("cross-origin-resource-policy"),
                HeaderValue::from_static(corp.as_str()),
            ));
        }
        if self.coop {
            documents.push((
                HeaderName::from_static("cross-origin-opener-policy"),
                HeaderValue::from_static("same-origin"),
            ));
        }
        if self.permissions {
            documents.push((
                HeaderName::from_static("permissions-policy"),
                HeaderValue::from_static(PERMISSIONS_POLICY),
            ));
        }
        if self.hsts
            && canonical_origin.is_some_and(|origin| {
                origin
                    .split_once("://")
                    .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("https"))
            })
        {
            let value = if self.include_subdomains {
                "max-age=63072000; includeSubDomains"
            } else {
                "max-age=63072000"
            };
            always.push((
                header::STRICT_TRANSPORT_SECURITY,
                HeaderValue::from_static(value),
            ));
        }
        SecurityValues {
            always: always.into_boxed_slice(),
            documents: documents.into_boxed_slice(),
        }
    }
}

/// Headers de segurança preparados no boot e aplicados por resposta.
#[derive(Clone, Debug)]
pub struct SecurityValues {
    always: Box<[(HeaderName, HeaderValue)]>,
    documents: Box<[(HeaderName, HeaderValue)]>,
}

impl SecurityValues {
    /// Headers válidos em qualquer resposta.
    #[must_use]
    pub fn always(&self) -> &[(HeaderName, HeaderValue)] {
        &self.always
    }

    /// Headers válidos só em documentos `text/html`.
    #[must_use]
    pub fn documents(&self) -> &[(HeaderName, HeaderValue)] {
        &self.documents
    }
}

/// `Permissions-Policy` fechada: nenhuma API sensível liberada por default.
const PERMISSIONS_POLICY: &str = "camera=(), geolocation=(), microphone=(), payment=(), usb=()";

/// Política já validada de uma operação.
#[derive(Clone, Debug)]
pub struct ResponsePolicy {
    op: OperationId,
    cache: CachePlan,
    vary: Box<[HeaderName]>,
    vary_value: Option<HeaderValue>,
    cookie: crate::contract::CookiePolicy,
    extra_cookies: &'static [crate::contract::CookiePolicy],
    content_type: &'static str,
    content_length: Option<u64>,
    handler_cache: bool,
    etag_prefix: Option<Box<str>>,
    origins: crate::contract::OriginPolicy,
    ancestors: Box<str>,
    cache_control_value: HeaderValue,
    baseline: Box<[(HeaderName, HeaderValue)]>,
    representation: Box<[(HeaderName, HeaderValue)]>,
    csp: crate::contract::Csp,
    referrer_policy: ReferrerPolicy,
    corp: Option<CrossOriginResourcePolicy>,
}

/// Hash estável (FNV-1a 64) do URI; não é criptográfico e não precisa ser.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn header_value(op: OperationId, value: &str) -> Result<HeaderValue, RouteError> {
    HeaderValue::from_str(value).map_err(|_| RouteError::PolicyMismatch {
        op,
        reason: "valor de header inválido",
    })
}

/// `Cache-Control` derivado do plano.
#[must_use]
pub fn cache_control(plan: CachePlan) -> String {
    let mut value = plan.visibility.cache_control().to_owned();
    if matches!(plan.visibility, Visibility::NoStore) {
        return value;
    }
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

pub fn build_vary(
    op: OperationId,
    declared: &'static [&'static str],
) -> Result<Box<[HeaderName]>, RouteError> {
    let mut names = declared
        .iter()
        .map(|name| {
            HeaderName::from_bytes(name.as_bytes()).map_err(|_| RouteError::PolicyMismatch {
                op,
                reason: "Vary com header inválido",
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    names.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    names.dedup();
    Ok(names.into_boxed_slice())
}
mod response;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
