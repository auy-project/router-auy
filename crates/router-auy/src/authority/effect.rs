//! Ledger de confirmação de efeitos consequentes.

use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;

use http::{HeaderMap, Method};

use super::Grant;
use crate::contract::{EffectClass, OperationId};
use crate::error::RouteError;

/// Future da porta de confirmação de efeito.
pub type ConfirmationFuture<'a> =
    Pin<Box<dyn Future<Output = Result<EffectDecision, RouteError>> + Send + 'a>>;

/// Pedido de decisão sobre um efeito consequente.
///
/// Carrega operação, método, path, classe de efeito, IP derivado, headers e a
/// prova de autorização (`Grant`) desta requisição. Não carrega o corpo: o
/// ledger consulta o estado que precisa pelo contexto opaco do `Grant` e pelo
/// id de confirmação, sem decodificar payload.
pub struct EffectRequest<'a> {
    /// Operação dona do efeito.
    pub operation: OperationId,
    /// Método HTTP.
    pub method: &'a Method,
    /// Path da requisição.
    pub path: &'a str,
    /// IP derivado da cadeia confiável.
    pub client_ip: Option<IpAddr>,
    /// Classe de efeito declarada.
    pub effect: EffectClass,
    /// Autorização já verificada nesta requisição, quando houver.
    pub grant: Option<&'a Grant>,
    /// Headers da requisição, inclusive o id de confirmação.
    pub headers: &'a HeaderMap,
    /// Id de confirmação apresentado, quando houver.
    pub confirmation: Option<&'a str>,
}

/// Decisão do ledger sobre um efeito consequente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectDecision {
    /// Efeito liberado para este pedido.
    Confirmed,
    /// Falta confirmação humana: o diff nomeado volta para o chamador.
    Pending {
        /// Id que o humano deve confirmar.
        id: String,
        /// Diff nomeado, já redigido pelo ledger.
        diff: String,
    },
    /// Efeito negado.
    Denied,
}

/// Porta do ledger de confirmação.
/// Não duplica `commons_auy`: quem concede é o ledger do root, não o agente.
///
/// O adaptador só chama; quem concede é o ledger do root, nunca o agente que
/// propôs o efeito. Retomada idempotente e vínculo com a identidade são
/// responsabilidade da implementação: use `request.grant` para amarrar a
/// confirmação ao sujeito/sessão e `request.effect`/headers para o diff.
pub trait ConfirmationLedger: Send + Sync {
    /// Decide o pedido de forma síncrona (compatibilidade).
    ///
    /// O default nega (`Forbidden`): um ledger que não decide não libera efeito.
    ///
    /// # Errors
    ///
    /// Devolve erro estruturado quando o ledger não consegue decidir.
    fn decide(&self, _request: &EffectRequest<'_>) -> Result<EffectDecision, RouteError> {
        Err(RouteError::Forbidden)
    }

    /// Decide o pedido de forma assíncrona.
    ///
    /// O default adapta [`Self::decide`]; ledgers que falam com KMS/outbox
    /// devem sobrescrever este método.
    fn decide_async<'a>(&'a self, request: &'a EffectRequest<'a>) -> ConfirmationFuture<'a> {
        let result = self.decide(request);
        Box::pin(async move { result })
    }
}
