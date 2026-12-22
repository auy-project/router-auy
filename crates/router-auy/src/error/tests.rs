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
        RouteError::domain(
            StatusCode::CONFLICT,
            ErrorEnvelope {
                code: "storage.state_conflict",
                message: Cow::Borrowed("conflito de estado"),
                reproduce: Cow::Borrowed("cargo test -p storage-auy --test contract"),
                hint: Some(Cow::Borrowed("releia o ETag observado")),
                retryable: false,
            },
        ),
    ];
    let mut codes = BTreeSet::new();
    for error in &errors {
        let code = error.code();
        assert!(Code::try_new(code).is_ok(), "código inválido: {code}");
        codes.insert(code);
    }
    assert_eq!(codes.len(), 18);
}

#[test]
fn domain_error_uses_declared_status_and_redacts_http_diagnostics() {
    let envelope = ErrorEnvelope {
        code: "storage.state_conflict",
        message: Cow::Borrowed("conflito de estado"),
        reproduce: Cow::Borrowed("cargo test -p storage-auy --test contract"),
        hint: Some(Cow::Borrowed("releia o ETag observado")),
        retryable: false,
    };
    let error = RouteError::domain(StatusCode::CONFLICT, envelope);
    assert_eq!(error.code(), "storage.state_conflict");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert!(!error.retryable());
    let diagnostic = error.envelope();
    assert_eq!(
        diagnostic.reproduce.as_ref(),
        "cargo test -p storage-auy --test contract"
    );
    assert_eq!(diagnostic.hint.as_deref(), Some("releia o ETag observado"));
    let http = error.http_envelope();
    assert_eq!(http.code, "storage.state_conflict");
    assert_eq!(http.message.as_ref(), "conflito de estado");
    assert!(http.reproduce.is_empty());
    assert!(http.hint.is_none());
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
