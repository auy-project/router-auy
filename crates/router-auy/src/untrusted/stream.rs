//! Resposta de conteúdo de usuário para qualquer corpo, inclusive stream.

use http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
    X_CONTENT_TYPE_OPTIONS,
};
use http::{HeaderMap, HeaderValue, Response, StatusCode};

use crate::asset::REPR_DIGEST;

use super::{DetectedType, Disposition, safe_filename};

/// Metadados de uma resposta de conteúdo não confiável.
///
/// O tipo é o detectado nos bytes; o nome só aparece sanitizado. `length` e
/// `repr_digest` são opcionais para frames sem tamanho conhecido, mas quando
/// presentes saem exatamente como o chamador os calculou — o streaming nunca
/// recalcula o digest da representação inteira.
#[derive(Clone, Copy, Debug)]
pub struct Untrusted<'a> {
    detected: DetectedType,
    name: Option<&'a str>,
    length: Option<u64>,
    repr_digest: Option<&'a HeaderValue>,
}

impl<'a> Untrusted<'a> {
    /// Começa a partir do tipo detectado.
    #[must_use]
    pub const fn new(detected: DetectedType) -> Self {
        Self {
            detected,
            name: None,
            length: None,
            repr_digest: None,
        }
    }

    /// Nome original do cliente; será sanitizado antes de virar header.
    #[must_use]
    pub const fn with_name(mut self, name: Option<&'a str>) -> Self {
        self.name = name;
        self
    }

    /// Tamanho exato da representação completa.
    #[must_use]
    pub const fn with_length(mut self, length: u64) -> Self {
        self.length = Some(length);
        self
    }

    /// `Repr-Digest` já calculado no upload, nunca recalculado sobre o stream.
    #[must_use]
    pub const fn with_repr_digest(mut self, digest: Option<&'a HeaderValue>) -> Self {
        self.repr_digest = digest;
        self
    }

    /// Headers fixos do conteúdo de usuário.
    #[must_use]
    pub fn headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        self.write_headers(&mut headers);
        headers
    }

    /// Aplica a política de headers a uma resposta já montada, sem trocar status
    /// nem corpo.
    pub fn apply_headers<B>(&self, response: &mut Response<B>) {
        self.write_headers(response.headers_mut());
    }

    /// Resposta `200 OK` com o corpo informado e os headers fixos.
    #[must_use]
    pub fn response<B>(&self, body: B) -> Response<B> {
        let mut response = Response::new(body);
        self.write_headers(response.headers_mut());
        *response.status_mut() = StatusCode::OK;
        response
    }

    fn write_headers(&self, headers: &mut HeaderMap) {
        let filename = safe_filename(self.name, self.detected);
        let disposition = match self.detected.disposition() {
            Disposition::Inline => "inline",
            Disposition::Attachment => "attachment",
        };
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static(self.detected.content_type()),
        );
        headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
        headers.insert(
            CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; sandbox"),
        );
        headers.insert(
            CONTENT_DISPOSITION,
            HeaderValue::from_str(&format!("{disposition}; filename=\"{filename}\""))
                .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
        );
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
        if let Some(length) = self.length
            && let Ok(value) = HeaderValue::from_str(&length.to_string())
        {
            headers.insert(CONTENT_LENGTH, value);
        }
        if let Some(digest) = self.repr_digest {
            headers.insert(REPR_DIGEST, digest.clone());
        }
    }
}

/// Resposta `200 OK` para conteúdo de usuário vindo de qualquer corpo.
///
/// Mantém os mesmos headers de [`super::serve_untrusted`] sem bufferizar o
/// corpo. Para `206`/`304`/`416`, monte o corpo/status e aplique
/// [`Untrusted::apply_headers`] ou [`Untrusted::headers`]; o digest continua
/// sendo o da representação completa.
#[must_use]
pub fn serve_untrusted_stream<'a, B>(
    body: B,
    detected: DetectedType,
    name: Option<&'a str>,
    length: Option<u64>,
    repr_digest: Option<&'a HeaderValue>,
) -> Response<B> {
    let mut meta = Untrusted::new(detected)
        .with_name(name)
        .with_repr_digest(repr_digest);
    if let Some(length) = length {
        meta = meta.with_length(length);
    }
    meta.response(body)
}
