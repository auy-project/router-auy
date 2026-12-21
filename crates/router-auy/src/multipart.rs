//! Decodificador opcional de `multipart/form-data`.
//!
//! Habilite a feature `multipart` e declare na rota:
//!
//! ```rust,ignore
//! #[route(POST, "/upload", "cms.media.create", body = Upload,
//!         body_decoder = router_auy::multipart::decode::<Upload>)]
//! struct UploadParams;
//! ```
//!
//! O stream é entregue ao implementador de [`FromMultipart`], que decide entre
//! ler campos de texto e enviar arquivos diretamente para o storage. O limite de
//! bytes da operação é aplicado antes do parser.

pub use axum::extract::multipart::Field;
pub use axum::extract::multipart::MultipartError;
use axum::extract::{FromRequest, Multipart};
use http::Request;
use http::request::Parts;
use http_body_util::Limited;

use crate::contract::{RequestBody, media_type};
use crate::error::RouteError;

pub use axum::extract::Multipart as MultipartStream;

/// Future boxed usada pelos decodificadores multipart.
pub use crate::contract::BodyFuture as MultipartFuture;

/// Constrói um valor tipado a partir de um stream multipart.
///
/// A implementação recebe o [`MultipartStream`] e controla cada [`Field`]: campos
/// de texto com `field.text()` ou arquivos com `field.chunk()`/`field.data()`.
/// Nenhum arquivo precisa ser carregado inteiro em memória pelo núcleo.
pub trait FromMultipart: Sized + Send + 'static {
    /// Constrói o valor a partir do stream.
    fn from_multipart(multipart: MultipartStream) -> MultipartFuture<Self>;
}

/// Campos de texto de um formulário multipart.
///
/// Cada campo de texto é lido por inteiro. Para arquivos grandes, implemente
/// [`FromMultipart`] no seu próprio tipo e encaminhe `field.chunk()` ao storage.
#[derive(Debug, Default, serde::Deserialize)]
pub struct TextFields {
    /// Pares nome/valor na ordem em que chegaram.
    pub values: Vec<(String, String)>,
}

impl FromMultipart for TextFields {
    fn from_multipart(mut multipart: MultipartStream) -> MultipartFuture<Self> {
        Box::pin(async move {
            let mut values = Vec::new();
            while let Some(field) = multipart.next_field().await.map_err(field_error)? {
                if field.file_name().is_some() {
                    continue;
                }
                let name = field.name().unwrap_or_default().to_owned();
                let value = field.text().await.map_err(field_error)?;
                values.push((name, value));
            }
            Ok(Self { values })
        })
    }
}

/// Decodificador de corpo para `#[route(..., body = T, body_decoder = decode::<T>)]`.
pub fn decode<T>(parts: Parts, body: RequestBody, limit: usize) -> MultipartFuture<T>
where
    T: FromMultipart,
{
    Box::pin(async move {
        if !media_type(&parts.headers).eq_ignore_ascii_case("multipart/form-data") {
            return Err(RouteError::UnsupportedMediaType);
        }
        let body = Limited::new(body, limit);
        let request = Request::from_parts(parts, axum::body::Body::new(body));
        let multipart = Multipart::from_request(request, &())
            .await
            .map_err(|error| crate::adapter::extraction_error("multipart inválido", error))?;
        T::from_multipart(multipart).await
    })
}

/// Converte erros de campo multipart para o envelope canônico da rota.
///
/// Reconhece `LengthLimitError` mesmo depois de múltiplas camadas de `Limited`,
/// devolvendo `413` em vez de `400` quando o corpo passa de `BUDGET`.
pub fn field_error(error: MultipartError) -> RouteError {
    let mut source: Option<&(dyn std::error::Error + 'static)> = std::error::Error::source(&error);
    while let Some(current) = source {
        if current
            .downcast_ref::<http_body_util::LengthLimitError>()
            .is_some()
        {
            return RouteError::BodyTooLarge;
        }
        source = current.source();
    }
    crate::adapter::extraction_error("multipart inválido", error)
}
