#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Resposta revalidada de documentos selados e assets montados.

use axum::response::Response;
use http::{HeaderMap, HeaderValue, Method};

use crate::contract::ETag;

use super::{Asset, revalidated_response};

const DOCUMENT_CACHE: HeaderValue = HeaderValue::from_static("public, no-cache");

impl Asset {
    /// Constrói a resposta de um documento selado para uma requisição condicional.
    ///
    /// Uso típico em operação com `HANDLER_CACHE`: a identidade vem do manifesto,
    /// não da rota. Emite `ETag`, `Repr-Digest`, `Content-Type`, `Content-Length`,
    /// `Cache-Control: public, no-cache` e corpo vazio em `HEAD`. `If-Match`,
    /// `If-None-Match`, `If-Modified-Since` e `If-Unmodified-Since` decidem
    /// `200`, `304` ou `412`.
    #[must_use]
    pub fn document_response(&self, method: &Method, headers: &HeaderMap) -> Response {
        revalidated_response(self, method, headers, &DOCUMENT_CACHE)
    }
}

/// Compara `If-Match` (forte) ou `If-None-Match` (fraca) com o `ETag` do asset.
pub fn etag_matches(value: &HeaderValue, etag: &ETag, strong_only: bool) -> bool {
    let Ok(text) = value.to_str() else {
        return false;
    };
    if text.trim() == "*" {
        return true;
    }
    text.split(',').any(|candidate| {
        let candidate = candidate.trim();
        let (weak, tag) = candidate
            .strip_prefix("W/")
            .map_or((false, candidate), |rest| (true, rest));
        if strong_only && weak {
            return false;
        }
        tag.strip_prefix('"').and_then(|tag| tag.strip_suffix('"')) == Some(etag.opaque())
    })
}
