//! Corpo de request como stream e ponto de extensão de decodificação.
//!
//! O núcleo não conhece `axum`: o corpo é um `http_body::Body` caixa, com erro
//! convertido para `RouteError`. O adaptador transforma o corpo do framework nesse
//! tipo antes de chamar o decodificador declarado pela operação.

use std::{future::Future, pin::Pin};

use bytes::Bytes;
use http::{HeaderMap, request::Parts};
use http_body::Body as HttpBody;

use crate::error::RouteError;

/// Corpo de request como stream de frames, neutro ao adaptador.
///
/// O adaptador converte o erro do framework para `RouteError`; o decodificador
/// recebe o stream sem bufferizar a representação inteira.
pub type RequestBody = Box<dyn HttpBody<Data = Bytes, Error = RouteError> + Unpin + Send>;

/// Future devolvida por um decodificador de corpo.
pub type BodyFuture<T> = Pin<Box<dyn Future<Output = Result<T, RouteError>> + Send>>;

/// Decodificador de corpo fornecido pelo consumidor.
///
/// Recebe a cabeça da requisição, o corpo em stream e o limite de bytes da
/// operação. O valor devolvido é exposto ao handler por `Ctx::decoded_body`.
pub type BodyDecoder<T> = fn(Parts, RequestBody, usize) -> BodyFuture<T>;

/// Tipo de mídia sem parâmetros, para o decodificador escolher sua entrada.
#[must_use]
pub fn media_type(headers: &HeaderMap) -> &str {
    headers
        .get(http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(';').next().unwrap_or(value).trim())
        .unwrap_or_default()
}
