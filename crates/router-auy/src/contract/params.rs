//! Identidade da operação, parâmetros de path e corpos projetáveis.

use std::convert::Infallible;
use std::fmt;

use bytes::Bytes;
use commons_auy::auy_trace_result;
use http::Uri;
use http_body::Body;
use serde::de::DeserializeOwned;

use crate::error::RouteError;

/// Identidade estável de uma operação.
///
/// O formato é o mesmo aceito por `WebMCP`: 1–128 caracteres ASCII de
/// `[A-Za-z0-9_.-]`. `from_static` não valida; `try_new` e `finish` validam.
///
/// Não duplica `commons_auy::operation::OperationId`: aqui o valor é `&'static str`
/// e a construção é `const`, porque o registry nasce de `RouteSpec` em compile time.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationId(&'static str);

impl OperationId {
    /// Constrói sem validar. Use só em contexto de contrato; `finish` valida o registry.
    #[must_use]
    pub const fn from_static(value: &'static str) -> Self {
        Self(value)
    }

    /// Constrói validando o formato.
    pub fn try_new(value: &'static str) -> Result<Self, RouteError> {
        auy_trace_result!(public, "route", "route.operation_id.try_new", {
            Self(value).validate()
        })
    }

    /// Valida o formato.
    pub fn validate(self) -> Result<Self, RouteError> {
        auy_trace_result!(public, "route", "route.operation_id.validate", {
            Self::validate_inner(self)
        })
    }

    fn validate_inner(self) -> Result<Self, RouteError> {
        if self.0.is_empty() || self.0.len() > 128 {
            return Err(RouteError::InvalidRequest {
                reason: "operation id deve ter 1–128 caracteres",
            });
        }
        if !self
            .0
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
        {
            return Err(RouteError::InvalidRequest {
                reason: "operation id aceita apenas [A-Za-z0-9_.-]",
            });
        }
        Ok(self)
    }

    /// Texto da operação.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// Nome de teste convencional derivado do id: `op_` seguido do id com
    /// caracteres não alfanuméricos trocados por `_`.
    ///
    /// O registry recusa dois ids com o mesmo nome de teste, para que a
    /// convenção não colida.
    #[must_use]
    pub fn test_name(self) -> String {
        let mut name = String::with_capacity(self.0.len().saturating_add(3));
        name.push_str("op_");
        for byte in self.0.bytes() {
            name.push(if byte.is_ascii_alphanumeric() {
                char::from(byte)
            } else {
                '_'
            });
        }
        name
    }
}

impl fmt::Display for OperationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl fmt::Debug for OperationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "OperationId({:?})", self.0)
    }
}

/// Parâmetros de path tipados.
///
/// A macro `#[route]` gera a implementação para o struct de parâmetros declarado no handler;
/// declare os campos com `#[derive(Deserialize)]` (ou implemente `PathParams` manualmente).
#[diagnostic::on_unimplemented(
    message = "`{Self}` não é um path tipado",
    label = "o router recusa `Path<String>`/`HashMap` como parâmetros",
    note = "declare o struct de parâmetros com `#[derive(Deserialize)]` sob `#[route]` (ou implemente `PathParams`); use `Ctx<R>`, não `Path<String>`"
)]
pub trait PathParams: DeserializeOwned {
    /// O path com capturas, por exemplo `/orders/{id}`.
    const PATH: &'static str;

    /// URI reversa percent-encoded.
    fn to_uri(&self) -> Uri;
}

/// Corpo vazio: a resposta sem representação (`304`, `303`, `418` textual não).
///
/// `http-body` não traz `Empty`; este tipo cobre a necessidade sem dependência nova.
#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyBody;

impl Body for EmptyBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(None)
    }

    fn is_end_stream(&self) -> bool {
        true
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(0)
    }
}

/// Corpo com uma única carga de bytes.
///
/// Cobre respostas de corpo estático pequeno (`418`, redirect com mensagem) sem
/// depender de `http-body-util`, que não é dependência do crate.
#[derive(Clone, Debug)]
pub struct BytesBody(Option<Bytes>);

impl BytesBody {
    /// Corpo com a carga declarada.
    #[must_use]
    pub const fn new(bytes: Bytes) -> Self {
        Self(Some(bytes))
    }
}

impl Body for BytesBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(self.0.take().map(|bytes| Ok(http_body::Frame::data(bytes))))
    }

    fn is_end_stream(&self) -> bool {
        self.0.is_none()
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(
            self.0
                .as_ref()
                .map_or(0, |bytes| u64::try_from(bytes.len()).unwrap_or(u64::MAX)),
        )
    }
}

/// Projeção de uma saída de caso de uso em resposta HTTP.
#[diagnostic::on_unimplemented(
    message = "`{Self}` não é uma saída projetável",
    label = "a saída precisa implementar `Project`",
    note = "devolva `http::Response<B>` ou implemente `Project` para o seu tipo"
)]
pub trait Project {
    /// Corpo produzido.
    type Body: Body<Data = Bytes> + Send + 'static;

    /// Converte em resposta `http`.
    fn project(self) -> http::Response<Self::Body>;
}

impl<B> Project for http::Response<B>
where
    B: Body<Data = Bytes> + Send + 'static,
{
    type Body = B;

    fn project(self) -> Self {
        self
    }
}
