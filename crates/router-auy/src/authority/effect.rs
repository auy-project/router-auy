//! Ledger de confirmação de efeitos consequentes.

use std::net::IpAddr;

use http::Method;

use crate::contract::OperationId;
use crate::error::RouteError;

/// Pedido de decisão sobre um efeito consequente.
///
/// Carrega o que o adaptador sabe: operação, método, path, IP derivado e o id de
/// confirmação apresentado pelo chamador. Não carrega o corpo nem a identidade:
/// o ledger consulta o que precisar por conta própria.
pub struct EffectRequest<'a> {
    /// Operação dona do efeito.
    pub operation: OperationId,
    /// Método HTTP.
    pub method: &'a Method,
    /// Path da requisição.
    pub path: &'a str,
    /// IP derivado da cadeia confiável.
    pub client_ip: Option<IpAddr>,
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
/// responsabilidade da implementação.
pub trait ConfirmationLedger: Send + Sync {
    /// Decide o pedido.
    ///
    /// # Errors
    ///
    /// Devolve erro estruturado quando o ledger não consegue decidir.
    fn decide(&self, request: &EffectRequest<'_>) -> Result<EffectDecision, RouteError>;
}
