//! Autoridade por requisição: decisão, CSRF, origem, IP e rate limit.
//!
//! Nenhum controle aqui concede permissão. Origem, IP e rate limit restringem;
//! a decisão autoriza; o destino confirma.

use std::any::Any;
use std::fmt;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;

use http::{HeaderMap, Method};

use crate::contract::{EffectClass, OperationId};
use crate::error::RouteError;

pub(crate) mod csrf;
pub(crate) mod effect;
pub(crate) mod ip;
pub(crate) mod rate;
#[cfg(test)]
pub(crate) mod tests;

pub use csrf::CsrfConfig;
pub use effect::{ConfirmationFuture, ConfirmationLedger, EffectDecision, EffectRequest};
pub use ip::{IpPolicy, IpPolicySet, TrustedProxies, client_ip};
pub use rate::{NonceSource, RateKey, RateLimitPolicy, RateLimiter};

/// Future da porta de autorização.
pub type AuthorizerFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Authorization, RouteError>> + Send + 'a>>;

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
    /// Classe de efeito declarada pela operação.
    pub effect: EffectClass,
}

/// Mecanismo pelo qual a autorização foi provada.
///
/// O mecanismo não concede permissão: apenas informa ao adaptador se a
/// credencial depende de cookie de sessão e, portanto, de CSRF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AuthMechanism {
    /// Sessão entregue por cookie `__Host-`; mutação insegura exige CSRF.
    Session,
    /// Credencial explícita (bearer/API key) fora de cookie; dispensa CSRF.
    Bearer,
    /// Capacidade assinada no path/URL; dispensa CSRF.
    Capability,
}

/// Resultado público de uma decisão favorável do `Authorizer`.
///
/// Carrega o mecanismo e um contexto opaco fornecido pelo composition root
/// (por exemplo, `VerifiedIdentity`/`SessionView` do `auth-auy`). O adaptador
/// transforma isso no [`Grant`] selado; o handler nunca fabrica um `Grant`.
#[derive(Clone)]
pub struct Authorization {
    mechanism: AuthMechanism,
    context: Option<Arc<dyn Any + Send + Sync>>,
}

impl fmt::Debug for Authorization {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Authorization")
            .field("mechanism", &self.mechanism)
            .field("has_context", &self.context.is_some())
            .finish()
    }
}

impl Authorization {
    /// Permite por sessão de cookie; mutação insegura continua exigindo CSRF.
    #[must_use]
    pub const fn session() -> Self {
        Self {
            mechanism: AuthMechanism::Session,
            context: None,
        }
    }

    /// Permite por bearer/API key; dispensa CSRF.
    #[must_use]
    pub const fn bearer() -> Self {
        Self {
            mechanism: AuthMechanism::Bearer,
            context: None,
        }
    }

    /// Permite por capability assinada; dispensa CSRF.
    #[must_use]
    pub const fn capability() -> Self {
        Self {
            mechanism: AuthMechanism::Capability,
            context: None,
        }
    }

    /// Anexa contexto opaco de identidade/sessão para o handler.
    #[must_use]
    pub fn with_context(mut self, context: impl Any + Send + Sync + 'static) -> Self {
        self.context = Some(Arc::new(context));
        self
    }

    /// Mecanismo da autorização.
    #[must_use]
    pub const fn mechanism(&self) -> AuthMechanism {
        self.mechanism
    }

    /// Contexto opaco anexado, quando o tipo confere.
    #[must_use]
    pub fn context<T: Any + Send + Sync + 'static>(&self) -> Option<&T> {
        self.context
            .as_deref()
            .and_then(|value| value.downcast_ref::<T>())
    }
}

/// Porta de autorização. `auth-auy` a implementa no root.
/// Não duplica `commons_auy`: autorização é decisão por requisição do root.
///
/// `authorize` mantém a implementação síncrona histórica e produz uma
/// autorização por sessão (CSRF preservado). Implementações que precisam
/// consultar sessão, risco ou fator de forma assíncrona sobrescrevem `decide`
/// e devolvem [`Authorization::bearer`] ou [`Authorization::capability`] quando
/// for o caso. O default nega (`Forbidden`), nunca concede por omissão.
pub trait Authorizer: Send + Sync {
    /// Autoriza ou nega de forma síncrona.
    fn authorize(&self, _context: &AuthContext<'_>) -> Result<(), RouteError> {
        Err(RouteError::Forbidden)
    }

    /// Decide de forma assíncrona e devolve o mecanismo verificado.
    ///
    /// O default adapta `authorize`, classificando o sucesso como sessão.
    fn decide<'a>(&'a self, context: &'a AuthContext<'_>) -> AuthorizerFuture<'a> {
        let result = self.authorize(context).map(|()| Authorization::session());
        Box::pin(async move { result })
    }
}

/// Prova selada de que a decisão aconteceu. Só o adaptador emite.
///
/// Um `Grant` presente na requisição também carrega o contexto opaco que o
/// autorizador devolveu. O handler lê com `Ctx::authorization` ou
/// `Ctx::authorization_context` no adaptador `axum`.
#[derive(Clone)]
pub struct Grant {
    mechanism: AuthMechanism,
    context: Option<Arc<dyn Any + Send + Sync>>,
}

impl fmt::Debug for Grant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Grant")
            .field("mechanism", &self.mechanism)
            .field("has_context", &self.context.is_some())
            .finish()
    }
}

impl Grant {
    #[cfg(feature = "axum-adapter")]
    pub(crate) fn new(authorization: Authorization) -> Self {
        Self {
            mechanism: authorization.mechanism,
            context: authorization.context,
        }
    }

    /// Mecanismo verificado pelo autorizador.
    #[must_use]
    pub const fn mechanism(&self) -> AuthMechanism {
        self.mechanism
    }

    /// Contexto opaco anexado pelo autorizador, quando o tipo confere.
    #[must_use]
    pub fn context<T: Any + Send + Sync + 'static>(&self) -> Option<&T> {
        self.context
            .as_deref()
            .and_then(|value| value.downcast_ref::<T>())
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
