//! CSRF por double-submit assinado: token, validação e configuração.

use std::sync::Arc;

use commons_auy::auy_trace_result;
use hmac::{Hmac, Mac};
use http::HeaderMap;
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::error::RouteError;
use crate::policy::cookie_value;

/// HMAC de double-submit: segredo e sessão são do router, não do commons
/// (`diagnostic`/`telemetry` não modelam token nem chave).
type HmacSha256 = Hmac<Sha256>;

/// Configuração de CSRF por double-submit assinado.
///
/// Não duplica contrato do commons: `__Host-` e o vínculo com a sessão são regras HTTP deste módulo.
#[derive(Clone)]
pub struct CsrfConfig {
    secret: Arc<[u8]>,
    cookie: &'static str,
    header: &'static str,
    field: &'static str,
    session_cookie: &'static str,
}

impl CsrfConfig {
    /// Cria a configuração. O segredo vem do root, nunca do request.
    #[must_use]
    pub fn new(secret: impl Into<Vec<u8>>, session_cookie: &'static str) -> Self {
        Self {
            secret: Arc::from(secret.into()),
            cookie: "__Host-csrf",
            header: "x-csrf-token",
            field: "_csrf",
            session_cookie,
        }
    }

    /// Nome do cookie CSRF.
    #[must_use]
    pub const fn cookie_name(&self) -> &'static str {
        self.cookie
    }

    /// Sobrescreve os nomes de cookie e header.
    ///
    /// Existe para o composition root alinhar o que o formulário SSR emite com o
    /// que o adaptador valida; o prefixo `__Host-` continua obrigatório.
    #[must_use]
    pub const fn with_names(mut self, cookie: &'static str, header: &'static str) -> Self {
        self.cookie = cookie;
        self.header = header;
        self
    }

    /// Nome do header CSRF.
    #[must_use]
    pub const fn header_name(&self) -> &'static str {
        self.header
    }

    /// Nome do campo de formulário que pode carregar o token.
    #[must_use]
    pub const fn field_name(&self) -> &'static str {
        self.field
    }

    /// Sobrescreve o campo de formulário aceito como token (`_csrf` por default).
    #[must_use]
    pub const fn with_field(mut self, field: &'static str) -> Self {
        self.field = field;
        self
    }

    /// Token ligado à sessão.
    pub fn token(&self, session: &str) -> Result<String, RouteError> {
        let mut mac =
            HmacSha256::new_from_slice(&self.secret).map_err(|_| RouteError::UnsafeManifest {
                reason: "chave HMAC inválida",
            })?;
        mac.update(session.as_bytes());
        Ok(hex::encode(mac.finalize().into_bytes()))
    }

    /// Valida presença, double-submit, vínculo com a sessão e tempo constante.
    pub fn validate(&self, headers: &HeaderMap) -> Result<(), RouteError> {
        auy_trace_result!(public, "route", "route.csrf.validate", {
            self.validate_inner(headers, None)
        })
    }

    /// Valida usando o header ou, na ausência dele, o token extraído do campo
    /// de formulário (`field_name`).
    #[cfg(feature = "axum-adapter")]
    pub(crate) fn validate_with_token(
        &self,
        headers: &HeaderMap,
        form_token: Option<&[u8]>,
    ) -> Result<(), RouteError> {
        auy_trace_result!(internal, "route", "route.csrf.validate_form", {
            self.validate_inner(headers, form_token)
        })
    }

    fn validate_inner(
        &self,
        headers: &HeaderMap,
        form_token: Option<&[u8]>,
    ) -> Result<(), RouteError> {
        let session =
            cookie_value(headers, self.session_cookie).ok_or(RouteError::Unauthenticated)?;
        let cookie_token = cookie_value(headers, self.cookie).ok_or(RouteError::CsrfInvalid)?;
        let presented = headers
            .get(self.header)
            .map(http::HeaderValue::as_bytes)
            .or(form_token)
            .ok_or(RouteError::CsrfInvalid)?;
        if !bool::from(cookie_token.as_bytes().ct_eq(presented)) {
            return Err(RouteError::CsrfInvalid);
        }
        if self.token_matches(session, presented)? {
            Ok(())
        } else {
            Err(RouteError::CsrfInvalid)
        }
    }

    /// Compara o token em tempo constante sem construir a string hex.
    fn token_matches(&self, session: &str, presented: &[u8]) -> Result<bool, RouteError> {
        let mut mac =
            HmacSha256::new_from_slice(&self.secret).map_err(|_| RouteError::UnsafeManifest {
                reason: "chave HMAC inválida",
            })?;
        mac.update(session.as_bytes());
        let expected = mac.finalize().into_bytes();
        if presented.len() != expected.len().saturating_mul(2) {
            return Ok(false);
        }
        let mut encoded = [0_u8; 64];
        hex::encode_to_slice(expected, &mut encoded).map_err(|_| RouteError::InvalidRequest {
            reason: "token CSRF inválido",
        })?;
        Ok(bool::from(encoded.ct_eq(presented)))
    }

    /// Valida segredo e escopo do cookie no boot.
    pub fn validate_config(&self) -> Result<(), RouteError> {
        if self.secret.len() < 32 {
            return Err(RouteError::UnsafeManifest {
                reason: "segredo CSRF curto",
            });
        }
        if !self.session_cookie.starts_with("__Host-") {
            return Err(RouteError::UnsafeManifest {
                reason: "cookie de sessão CSRF exige __Host-",
            });
        }
        if !self.cookie.starts_with("__Host-") {
            return Err(RouteError::UnsafeManifest {
                reason: "cookie CSRF exige __Host-",
            });
        }
        if self.header.is_empty()
            || !self
                .header
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(RouteError::UnsafeManifest {
                reason: "header CSRF precisa ser token minúsculo",
            });
        }
        if self.field.is_empty()
            || !self
                .field
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err(RouteError::UnsafeManifest {
                reason: "campo CSRF inválido",
            });
        }
        Ok(())
    }
}
