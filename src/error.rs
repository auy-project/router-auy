//! Erro canônico: `code`, `message`, `reproduce`, `hint` e `retryable`.
//!
//! O envelope é a forma pública do erro. `stdout` é dado; `stderr` é log. A dica nunca repete
//! valor sensível e a operação desconhecida sempre devolve as opções válidas.

use std::borrow::Cow;
use std::sync::Arc;

use http::{Method, StatusCode};
use serde::Serialize;

use crate::contract::OperationId;

/// Falha do contrato, do registry ou da política.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RouteError {
    /// Operação não existe no registry fechado.
    #[error("operação desconhecida: {op}")]
    UnmatchedOperation {
        /// Operação pedida.
        op: OperationId,
        /// Operações válidas, em ordem canônica.
        valid: Arc<[OperationId]>,
    },
    /// Parâmetro de path ausente, órfão ou inválido.
    #[error("parâmetro inválido para {op}: {field}")]
    InvalidParams {
        /// Operação dona da rota.
        op: OperationId,
        /// Campo recusado.
        field: &'static str,
    },
    /// A mesma operação foi montada duas vezes.
    #[error("operação duplicada: {op}")]
    DuplicateOperation {
        /// Operação repetida.
        op: OperationId,
    },
    /// Dois handlers disputam o mesmo método e path.
    #[error("conflito de rota: {method} {path} com {with}")]
    RouteConflict {
        /// Método em conflito.
        method: Method,
        /// Path normalizado.
        path: Box<str>,
        /// Operação que já ocupava a rota.
        with: OperationId,
    },
    /// Política incoerente com a operação.
    #[error("política inválida para {op}: {reason}")]
    PolicyMismatch {
        /// Operação afetada.
        op: OperationId,
        /// Motivo curto e acionável.
        reason: &'static str,
    },
    /// Manifesto inseguro: o boot deve recusar.
    #[error("manifesto inseguro: {reason}")]
    UnsafeManifest {
        /// Regra violada.
        reason: &'static str,
    },
    /// Origem fora da allowlist.
    #[error("origem negada")]
    OriginDenied,
    /// Token CSRF ausente, trocado ou inválido.
    #[error("csrf inválido")]
    CsrfInvalid,
    /// Nenhuma decisão de autenticação.
    #[error("não autenticado")]
    Unauthenticated,
    /// Decisão de autenticação sem permissão para a ação.
    #[error("proibido")]
    Forbidden,
    /// Request malformado ou fora do contrato.
    #[error("requisição inválida: {reason}")]
    InvalidRequest {
        /// Motivo curto.
        reason: &'static str,
    },
    /// Limite declarado excedido.
    #[error("limite excedido: {limit}")]
    LimitExceeded {
        /// Nome do limite.
        limit: &'static str,
        /// Espera sugerida ao cliente, quando a política declara uma.
        retry_after: Option<std::time::Duration>,
    },
    /// Path desconhecido no registry.
    #[error("path desconhecido")]
    UnmatchedPath {
        /// Operações válidas, em ordem canônica.
        valid: Arc<[OperationId]>,
    },
    /// Método não permitido no path.
    #[error("método {method} não permitido em {path}")]
    MethodNotAllowed {
        /// Método pedido.
        method: Method,
        /// Path.
        path: Box<str>,
        /// Métodos permitidos.
        allow: String,
    },
    /// Pré-condição HTTP falhou.
    #[error("pré-condição falhou")]
    PreconditionFailed,
    /// Requisição 0-RTT: repetir sem dados antecipados.
    #[error("requisição antecipada")]
    TooEarly,
    /// Efeito consequente à espera de confirmação humana.
    #[error("confirmação necessária: {id}")]
    ConfirmationRequired {
        /// Id a confirmar.
        id: Box<str>,
        /// Diff nomeado, já redigido pelo ledger.
        diff: Box<str>,
    },
}

impl RouteError {
    /// Código estável do envelope.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnmatchedOperation { .. }
            | Self::UnmatchedPath { .. }
            | Self::MethodNotAllowed { .. } => "unmatched.operation",
            Self::InvalidParams { .. } => "route.invalid_params",
            Self::DuplicateOperation { .. }
            | Self::RouteConflict { .. }
            | Self::PolicyMismatch { .. }
            | Self::UnsafeManifest { .. } => "route.manifest_invalid",
            Self::OriginDenied => "origin.denied",
            Self::CsrfInvalid => "csrf.invalid",
            Self::Unauthenticated => "auth.unauthenticated",
            Self::Forbidden => "auth.forbidden",
            Self::InvalidRequest { .. } => "route.invalid_request",
            Self::PreconditionFailed => "route.precondition_failed",
            Self::TooEarly => "route.too_early",
            Self::ConfirmationRequired { .. } => "effect.confirmation_required",
            Self::LimitExceeded { .. } => "route.limit_exceeded",
        }
    }

    /// Status HTTP sugerido para a falha.
    #[must_use]
    pub const fn status(&self) -> StatusCode {
        match self {
            Self::UnmatchedOperation { .. } | Self::UnmatchedPath { .. } => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed { .. } => StatusCode::METHOD_NOT_ALLOWED,
            Self::InvalidParams { .. } | Self::InvalidRequest { .. } => StatusCode::BAD_REQUEST,
            Self::OriginDenied | Self::CsrfInvalid | Self::Forbidden => StatusCode::FORBIDDEN,
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::PreconditionFailed => StatusCode::PRECONDITION_FAILED,
            Self::TooEarly => StatusCode::TOO_EARLY,
            Self::ConfirmationRequired { .. } => StatusCode::CONFLICT,
            Self::LimitExceeded { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::DuplicateOperation { .. }
            | Self::RouteConflict { .. }
            | Self::PolicyMismatch { .. }
            | Self::UnsafeManifest { .. } => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Envelope público, com dica redigida e opções válidas.
    #[must_use]
    pub fn envelope(&self) -> ErrorEnvelope {
        let reproduce = match self {
            Self::UnmatchedOperation { op, .. }
            | Self::InvalidParams { op, .. }
            | Self::DuplicateOperation { op }
            | Self::RouteConflict { with: op, .. }
            | Self::PolicyMismatch { op, .. } => {
                Cow::Owned(format!("cargo run -p auy -- run op={}", op.as_str()))
            }
            _ => Cow::Borrowed("cargo run -p auy -- verify module=route --strict"),
        };
        let hint = match self {
            Self::ConfirmationRequired { id, diff } => Some(Cow::Owned(format!(
                "Confirme {id} antes de repetir. Diff: {diff}"
            ))),
            Self::UnmatchedOperation { valid, .. } | Self::UnmatchedPath { valid } => {
                let options = valid
                    .iter()
                    .map(|op| op.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(Cow::Owned(format!("Operações válidas: {options}")))
            }
            Self::InvalidParams { .. } => Some(Cow::Borrowed(
                "Confira os newtypes de path; captura órfã não é aceita.",
            )),
            Self::MethodNotAllowed { allow, .. } => {
                Some(Cow::Owned(format!("Métodos válidos: {allow}")))
            }
            Self::CsrfInvalid => Some(Cow::Borrowed("Reenvie o formulário com o token da sessão.")),
            Self::Unauthenticated => Some(Cow::Borrowed("Autentique-se antes de repetir.")),
            Self::OriginDenied => Some(Cow::Borrowed("Use uma origem declarada no manifesto.")),
            _ => None,
        };
        ErrorEnvelope {
            code: self.code(),
            message: Cow::Owned(self.to_string()),
            reproduce,
            hint,
            retryable: matches!(self, Self::LimitExceeded { .. } | Self::TooEarly),
        }
    }
}

/// Forma serializável do erro.
#[derive(Debug, Clone, Serialize)]
pub struct ErrorEnvelope {
    /// Código estável.
    pub code: &'static str,
    /// Mensagem legível.
    pub message: Cow<'static, str>,
    /// Comando que reproduz.
    pub reproduce: Cow<'static, str>,
    /// Próxima ação, quando existe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<Cow<'static, str>>,
    /// Se repetir pode funcionar.
    pub retryable: bool,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn unknown_operation_lists_valid_options() {
        let error = RouteError::UnmatchedOperation {
            op: OperationId::from_static("missing"),
            valid: Arc::from([OperationId::from_static("show_order")]),
        };
        let envelope = error.envelope();
        assert_eq!(envelope.code, "unmatched.operation");
        assert!(
            envelope
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("show_order"))
        );
    }
}
