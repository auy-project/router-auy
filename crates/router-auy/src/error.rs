//! Erro canônico: `code`, `message`, `reproduce`, `hint` e `retryable`.
//!
//! O envelope é a forma pública do erro. `stdout` é dado; `stderr` é log. A dica nunca repete
//! valor sensível e a operação desconhecida sempre devolve as opções válidas.

use std::borrow::Cow;
use std::convert::Infallible;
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
    /// Credencial válida, mas a ação exige segundo fator/step-up.
    #[error("step-up de autenticação necessário")]
    StepUpRequired,
    /// Credencial válida, mas falta inscrição de fator exigido.
    #[error("inscrição de fator necessária")]
    EnrollmentRequired,
    /// Credencial válida, mas a ação exige revisão humana/antifraude.
    #[error("revisão de autenticação necessária")]
    ReviewRequired,
    /// Request malformado ou fora do contrato.
    #[error("requisição inválida: {reason}")]
    InvalidRequest {
        /// Motivo curto.
        reason: &'static str,
    },
    /// Corpo maior que o orçamento declarado.
    #[error("corpo excede o limite declarado")]
    BodyTooLarge,
    /// Tipo de mídia do corpo não aceito pela operação.
    #[error("tipo de mídia não suportado")]
    UnsupportedMediaType,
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
    #[error("método {method} não permitido")]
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

impl From<Infallible> for RouteError {
    fn from(value: Infallible) -> Self {
        match value {}
    }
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
            Self::StepUpRequired => "auth.step_up_required",
            Self::EnrollmentRequired => "auth.enrollment_required",
            Self::ReviewRequired => "auth.review_required",
            Self::InvalidRequest { .. } => "route.invalid_request",
            Self::BodyTooLarge => "route.body_too_large",
            Self::UnsupportedMediaType => "route.unsupported_media_type",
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
            Self::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::BodyTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::OriginDenied
            | Self::CsrfInvalid
            | Self::Forbidden
            | Self::StepUpRequired
            | Self::EnrollmentRequired
            | Self::ReviewRequired => StatusCode::FORBIDDEN,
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
                Cow::Owned(format!("cargo test -p router-auy -- {op}"))
            }
            _ => Cow::Borrowed("./tools/verify.sh"),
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
            Self::StepUpRequired => Some(Cow::Borrowed(
                "Conclua o segundo fator exigido antes de repetir a ação.",
            )),
            Self::EnrollmentRequired => Some(Cow::Borrowed(
                "Inscreva um fator aceito pela política antes de repetir a ação.",
            )),
            Self::ReviewRequired => Some(Cow::Borrowed(
                "A ação exige revisão humana antes de ser executada.",
            )),
            Self::OriginDenied => Some(Cow::Borrowed("Use uma origem declarada no manifesto.")),
            Self::UnsafeManifest { .. } => Some(Cow::Borrowed(
                "Corrija o manifesto no boot e rode ./tools/verify.sh.",
            )),
            Self::PolicyMismatch { .. } => Some(Cow::Borrowed(
                "Ajuste CACHE/AUTH/COOKIE/CSRF/ORIGINS do RouteSpec e rode ./tools/verify.sh.",
            )),
            Self::RouteConflict { with, .. } => Some(Cow::Owned(format!(
                "Método e path já pertencem a {with}; escolha outro par ou remova a duplicata."
            ))),
            Self::InvalidRequest { .. } => Some(Cow::Borrowed(
                "Use caminho interno e parâmetros tipados; veja link::tests.",
            )),
            Self::BodyTooLarge => Some(Cow::Borrowed(
                "Reduza o corpo ao limite declarado pela operação.",
            )),
            Self::UnsupportedMediaType => Some(Cow::Borrowed(
                "Envie application/json ou application/x-www-form-urlencoded.",
            )),
            Self::LimitExceeded { limit, .. } => Some(Cow::Owned(format!(
                "Aguarde antes de repetir; limite excedido: {limit}."
            ))),
            _ => None,
        };
        ErrorEnvelope {
            code: self.code(),
            message: Cow::Owned(self.to_string()),
            reproduce,
            hint,
            retryable: self.retryable(),
        }
    }

    /// Envelope para a resposta HTTP.
    ///
    /// Mantém `code`, `message` e `retryable`, mas não expõe o comando de
    /// reprodução nem dicas de boot/diagnóstico: esses campos pertencem a
    /// [`Self::envelope`], usado por CLI e logs.
    #[must_use]
    pub fn http_envelope(&self) -> ErrorEnvelope {
        ErrorEnvelope {
            code: self.code(),
            message: Cow::Owned(self.to_string()),
            reproduce: Cow::Borrowed(""),
            hint: None,
            retryable: self.retryable(),
        }
    }

    /// Se repetir a requisição pode funcionar.
    #[must_use]
    pub const fn retryable(&self) -> bool {
        matches!(self, Self::LimitExceeded { .. } | Self::TooEarly)
    }
}

/// `skip_serializing_if` para o comando de reprodução no envelope HTTP.
fn empty_text(value: &str) -> bool {
    value.is_empty()
}
/// Forma serializável do erro.
#[derive(Debug, Clone, Serialize)]
pub struct ErrorEnvelope {
    /// Código estável.
    pub code: &'static str,
    /// Mensagem legível.
    pub message: Cow<'static, str>,
    /// Comando que reproduz. Vazio no envelope HTTP.
    #[serde(skip_serializing_if = "empty_text")]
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
    #[test]
    fn every_code_follows_commons_grammar() {
        use commons_auy::diagnostic::Code;
        use std::collections::BTreeSet;

        let op = OperationId::from_static("show");
        let errors = [
            RouteError::UnmatchedOperation {
                op,
                valid: Arc::from([op]),
            },
            RouteError::InvalidParams { op, field: "id" },
            RouteError::DuplicateOperation { op },
            RouteError::RouteConflict {
                method: Method::GET,
                path: "/a".into(),
                with: op,
            },
            RouteError::PolicyMismatch { op, reason: "x" },
            RouteError::UnsafeManifest { reason: "x" },
            RouteError::OriginDenied,
            RouteError::CsrfInvalid,
            RouteError::Unauthenticated,
            RouteError::Forbidden,
            RouteError::StepUpRequired,
            RouteError::EnrollmentRequired,
            RouteError::ReviewRequired,
            RouteError::InvalidRequest { reason: "x" },
            RouteError::BodyTooLarge,
            RouteError::UnsupportedMediaType,
            RouteError::LimitExceeded {
                limit: "rate",
                retry_after: None,
            },
            RouteError::UnmatchedPath {
                valid: Arc::from([op]),
            },
            RouteError::MethodNotAllowed {
                method: Method::GET,
                path: "/a".into(),
                allow: "POST".into(),
            },
            RouteError::PreconditionFailed,
            RouteError::TooEarly,
            RouteError::ConfirmationRequired {
                id: "id".into(),
                diff: "diff".into(),
            },
        ];
        let mut codes = BTreeSet::new();
        for error in &errors {
            let code = error.code();
            assert!(Code::try_new(code).is_ok(), "código inválido: {code}");
            codes.insert(code);
        }
        assert_eq!(codes.len(), 17);
    }

    #[test]
    fn http_envelope_omits_diagnostics() {
        let error = RouteError::UnmatchedOperation {
            op: OperationId::from_static("missing"),
            valid: Arc::from([OperationId::from_static("show_order")]),
        };
        let envelope = error.http_envelope();
        let json = serde_json::to_value(&envelope).expect("json");
        assert_eq!(json["code"], "unmatched.operation");
        assert!(json.get("reproduce").is_none());
        assert!(json.get("hint").is_none());
        assert_eq!(json["retryable"], false);
        assert!(error.envelope().reproduce.contains("cargo test"));
    }

    #[test]
    fn body_errors_have_dedicated_status_and_are_not_retryable() {
        assert_eq!(
            RouteError::BodyTooLarge.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(
            RouteError::UnsupportedMediaType.status(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
        assert!(!RouteError::BodyTooLarge.retryable());
        assert!(!RouteError::UnsupportedMediaType.retryable());
    }

    #[test]
    fn method_not_allowed_message_does_not_echo_path() {
        let error = RouteError::MethodNotAllowed {
            method: Method::DELETE,
            path: "/secret/<script>".into(),
            allow: "GET".into(),
        };
        assert!(!error.envelope().message.contains("script"));
    }
}
