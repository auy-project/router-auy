//! Política e portas de rate limit e nonce.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use crate::contract::OperationId;
use crate::error::RouteError;

/// Política por operação, não duplicação do commons: ele não modela rajada,
/// reposição nem `Retry-After`.
/// Política de rate limit declarada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateLimitPolicy {
    /// Rajada.
    pub burst: u32,
    /// Reposição por segundo.
    pub per_second: u32,
    /// Espera sugerida no `Retry-After` de `429`, quando declarada.
    ///
    /// `None` não inventa valor: o header só existe se a política o declarar.
    pub retry_after: Option<Duration>,
}

impl RateLimitPolicy {
    /// Constrói a política.
    #[must_use]
    pub const fn new(burst: u32, per_second: u32) -> Self {
        Self {
            burst,
            per_second,
            retry_after: None,
        }
    }

    /// Declara a espera sugerida no `Retry-After`.
    #[must_use]
    pub const fn with_retry_after(mut self, retry_after: Duration) -> Self {
        self.retry_after = Some(retry_after);
        self
    }
}

/// Chave de rate limit. Não é identidade.
/// Não é `commons_auy::operation::OperationId`: a chave é derivada por requisição.
pub struct RateKey<'a> {
    /// Operação.
    pub operation: OperationId,
    /// IP derivado.
    pub client_ip: Option<IpAddr>,
    /// Sujeito, quando já houver.
    pub subject: Option<&'a str>,
}

/// Porta de rate limit. A implementação vive no adaptador.
/// Porta do adaptador, não do commons: o limite é por operação e por requisição.
pub trait RateLimiter: Send + Sync {
    /// Consome uma unidade ou nega.
    fn check(&self, key: &RateKey<'_>, policy: RateLimitPolicy) -> Result<(), RouteError>;
}

/// Porta de nonce para CSP.
/// Porta do adaptador, não do commons: o nonce é de resposta HTTP.
pub trait NonceSource: Send + Sync {
    /// Nonce novo por resposta.
    fn nonce(&self) -> Result<Arc<str>, RouteError>;
}
