//! `418 I'm a teapot`: rota de piada opt-in, sem superfície.
//!
//! O `418` não é [`crate::error::RouteError`], não é fallback e não é variante
//! de `404`/`405`: é uma operação normal que o consumidor registra, com corpo
//! constante, sem identidade e sem efeito. Ver `docs/design/14-teapot-418.md`.

use http::{HeaderValue, Response, StatusCode, header};

use crate::contract::{BytesBody, Project};

/// Corpo constante da resposta.
pub const BODY: &str = "I'm a teapot.";

/// Saída de uma operação `418` registrada pelo consumidor.
///
/// Não aceita parâmetro: nada da requisição entra na resposta.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Teapot;

impl Teapot {
    /// Status da resposta.
    pub const STATUS: StatusCode = StatusCode::IM_A_TEAPOT;
}

impl Project for Teapot {
    type Body = BytesBody;

    fn project(self) -> Response<BytesBody> {
        let mut response =
            Response::new(BytesBody::new(bytes::Bytes::from_static(BODY.as_bytes())));
        *response.status_mut() = Self::STATUS;
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        );
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from_static("13"));
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_length_is_constant() {
        assert_eq!(BODY.len(), 13);
        let response = Teapot.project();
        assert_eq!(response.status(), StatusCode::IM_A_TEAPOT);
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "13");
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/plain; charset=utf-8"
        );
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert!(response.headers().get(header::LOCATION).is_none());
        assert!(response.headers().get(header::SET_COOKIE).is_none());
    }
}
