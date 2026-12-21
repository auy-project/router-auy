//! Validador HTTP e resultado da avaliação condicional.
//!
//! Não duplica `commons_auy::spec::digest`: o commons dá os bytes do hash;
//! aqui vive o validador HTTP (força, aspas e regras de header).

use std::fmt;
use std::fmt::Write as _;

use http::HeaderValue;

use crate::error::RouteError;

/// ETag forte ou fraca.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ETag {
    weak: bool,
    value: Box<str>,
}

impl ETag {
    /// ETag forte.
    pub fn strong(value: impl Into<Box<str>>) -> Result<Self, RouteError> {
        Self::new(false, value.into())
    }

    /// ETag fraca.
    pub fn weak(value: impl Into<Box<str>>) -> Result<Self, RouteError> {
        Self::new(true, value.into())
    }

    fn new(weak: bool, value: Box<str>) -> Result<Self, RouteError> {
        if value.is_empty()
            || !value
                .bytes()
                .all(|byte| byte == 0x21 || (0x23..=0x7e).contains(&byte))
        {
            return Err(RouteError::InvalidRequest {
                reason: "etag opaque-tag inválida",
            });
        }
        Ok(Self { weak, value })
    }

    /// Validador fraco montado em uma única alocação.
    pub(crate) fn weak_from_parts(prefix: &str, hash: u64) -> Result<Self, RouteError> {
        let mut value = String::with_capacity(prefix.len().saturating_add(17));
        value.push_str(prefix);
        value.push('-');
        write!(value, "{hash:016x}").map_err(|_| RouteError::InvalidRequest {
            reason: "etag inválida",
        })?;
        Self::new(true, value.into_boxed_str())
    }

    /// Se é fraca.
    #[must_use]
    pub const fn is_weak(&self) -> bool {
        self.weak
    }

    /// Valor sem quotes.
    #[must_use]
    pub fn opaque(&self) -> &str {
        &self.value
    }

    /// Valor pronto para o header.
    pub fn to_header_value(&self) -> Result<HeaderValue, RouteError> {
        let mut bytes = Vec::with_capacity(self.value.len().saturating_add(4));
        if self.weak {
            bytes.extend_from_slice(b"W/\"");
        } else {
            bytes.push(b'"');
        }
        bytes.extend_from_slice(self.value.as_bytes());
        bytes.push(b'"');
        HeaderValue::from_bytes(&bytes).map_err(|_| RouteError::InvalidRequest {
            reason: "etag não é header válido",
        })
    }
}

impl fmt::Display for ETag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = if self.weak { "W/" } else { "" };
        write!(formatter, "{prefix}\"{}\"", self.value)
    }
}

/// Resultado da avaliação condicional, antes do caso de uso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conditional {
    /// Segue para o caso de uso.
    Proceed,
    /// `304`: responder só com metadados.
    NotModified,
    /// `412`: pré-condição falhou.
    PreconditionFailed,
}
