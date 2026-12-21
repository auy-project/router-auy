//! Autoridade por requisição: decisão, CSRF, origem, IP e rate limit.
//!
//! Nenhum controle aqui concede permissão. Origem, IP e rate limit restringem;
//! a decisão autoriza; o destino confirma.

use std::net::IpAddr;

use http::{HeaderMap, Method};

use crate::contract::OperationId;
use crate::error::RouteError;

pub(crate) mod csrf;
pub(crate) mod effect;
pub(crate) mod ip;
pub(crate) mod rate;
#[cfg(test)]
pub(crate) mod tests;

pub use csrf::CsrfConfig;
pub use effect::{ConfirmationLedger, EffectDecision, EffectRequest};
pub use ip::{IpPolicy, IpPolicySet, TrustedProxies, client_ip};
pub use rate::{NonceSource, RateKey, RateLimitPolicy, RateLimiter};

/// Contexto entregue ao autorizador.
pub struct AuthContext<'a> {
    /// Operação.
    pub operation: OperationId,
    /// Método.
    pub method: &'a Method,
    /// Path.
    pub path: &'a str,
    /// Headers.
    pub headers: &'a HeaderMap,
    /// IP derivado de cadeia confiável.
    pub client_ip: Option<IpAddr>,
}

/// Porta de autorização. `auth-auy` a implementa no root.
/// Não duplica `commons_auy`: autorização é decisão por requisição do root.
pub trait Authorizer: Send + Sync {
    /// Autoriza ou nega.
    fn authorize(&self, context: &AuthContext<'_>) -> Result<(), RouteError>;
}

/// Prova de que a decisão aconteceu. Só o adaptador emite.
#[derive(Clone, Copy, Debug)]
pub struct Grant {
    #[allow(dead_code, reason = "campo selado: a existência do tipo é a prova")]
    private: (),
}

#[cfg(feature = "axum-adapter")]
impl Grant {
    pub(crate) const fn new() -> Self {
        Self { private: () }
    }
}

#[cfg(all(test, feature = "axum-adapter"))]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "teste incluído fora do test target"
)]
mod integration {
    //! Prova de ponta a ponta: origem e CSRF são checados antes do handler.
    include!("../authority.test.rs");
}
