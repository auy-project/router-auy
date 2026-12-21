//! Construtores de resposta da superfície do router.
//!
//! Os tipos são os mesmos do adaptador (`http::Response<Body>`); não há
//! resposta própria nem `IntoResponse` paralelo. Para saída tipada, declare
//! `output = T` na rota e implemente [`crate::contract::Project`].

pub use crate::adapter::{Body, Response};

use http::HeaderValue;
use http::header::CONTENT_TYPE;

/// Resposta `200 OK` sem corpo.
#[must_use]
pub fn empty() -> Response {
    Response::new(Body::empty())
}

/// Resposta `200 OK` com corpo textual UTF-8 e
/// `Content-Type: text/plain; charset=utf-8`.
///
/// Sem `handler_cache`, a política da rota continua dona do `Content-Type`; a
/// rota deve declarar `content_type = "text/plain; charset=utf-8"` (ou
/// `handler_cache = true`) para a representação do handler prevalecer.
#[must_use]
pub fn text(body: impl Into<String>) -> Response {
    with_content_type(Body::from(body.into()), "text/plain; charset=utf-8")
}

/// Resposta `200 OK` com corpo HTML UTF-8 e
/// `Content-Type: text/html; charset=utf-8`.
///
/// Sem `handler_cache`, a política da rota continua dona do `Content-Type`; a
/// rota deve declarar `content_type = "text/html; charset=utf-8"` (ou
/// `handler_cache = true`) para a representação do handler prevalecer.
#[must_use]
pub fn html(body: impl Into<String>) -> Response {
    with_content_type(Body::from(body.into()), "text/html; charset=utf-8")
}

fn with_content_type(body: Body, content_type: &'static str) -> Response {
    let mut response = Response::new(body);
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
}

#[cfg(test)]
mod tests {
    use http_body_util::BodyExt as _;

    use super::*;

    #[allow(
        clippy::expect_used,
        reason = "teste com corpo em memória determinista"
    )]
    async fn body_of(response: Response) -> bytes::Bytes {
        response
            .into_body()
            .collect()
            .await
            .expect("corpo")
            .to_bytes()
    }

    #[allow(
        clippy::expect_used,
        reason = "teste com corpo em memória determinista"
    )]
    fn content_type(response: &Response) -> &str {
        response
            .headers()
            .get(CONTENT_TYPE)
            .expect("content-type")
            .to_str()
            .expect("ascii")
    }

    #[tokio::test]
    async fn response_helpers_set_status_body_and_content_type() {
        let empty_response = empty();
        assert_eq!(empty_response.status(), http::StatusCode::OK);
        assert!(!empty_response.headers().contains_key(CONTENT_TYPE));
        assert!(body_of(empty_response).await.is_empty());

        let plain = text("olá");
        assert_eq!(plain.status(), http::StatusCode::OK);
        assert_eq!(content_type(&plain), "text/plain; charset=utf-8");
        assert_eq!(body_of(plain).await.as_ref(), "olá".as_bytes());

        let page = html("<h1>olá</h1>");
        assert_eq!(page.status(), http::StatusCode::OK);
        assert_eq!(content_type(&page), "text/html; charset=utf-8");
        assert_eq!(body_of(page).await.as_ref(), "<h1>olá</h1>".as_bytes());
    }
}
