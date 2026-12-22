#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
//! Representação imutável do asset: identificadores e digest da representação.

use std::fmt;
use std::str;
use std::time::SystemTime;
#[cfg(feature = "axum-adapter")]
use std::time::UNIX_EPOCH;

use bytes::Bytes;
use commons_auy::spec::digest;
use http::{HeaderName, HeaderValue, Uri};

#[cfg(feature = "axum-adapter")]
use crate::contract::Conditional;
use crate::contract::ETag;
use crate::error::RouteError;
#[cfg(feature = "axum-adapter")]
use crate::policy::evaluate_conditional_representation;
#[cfg(feature = "axum-adapter")]
use axum::{
    body::Body,
    response::{IntoResponse, Response},
};
#[cfg(feature = "axum-adapter")]
use http::{HeaderMap, Method, StatusCode, header};

/// Nome canônico do digest da representação completa (RFC 9530).
pub const REPR_DIGEST: HeaderName = HeaderName::from_static("repr-digest");

/// Único cache permitido para asset: o `v` da URL precisa ser o hash do conteúdo.
pub static ASSET_CACHE: HeaderValue =
    HeaderValue::from_static("public, max-age=31536000, immutable");

/// Libera cache longo quando `?v=` da URI é exatamente `version`.
#[must_use]
pub fn versioned_cache(version: AssetVersion, uri: &Uri) -> Option<&'static HeaderValue> {
    let declared = uri
        .query()?
        .split('&')
        .find_map(|part| part.strip_prefix("v="))?;
    (declared == version.as_str()).then_some(&ASSET_CACHE)
}

/// Prefixo canônico de invalidação de URL: 12 hexadecimais do SHA-256 do conteúdo.
///
/// É o único modo de provar que um `Cache-Control` longo recebeu um hash real. O
/// valor é calculado pelo `router-auy` no boot ou no build; o consumidor nunca
/// escreve o hash à mão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AssetVersion([u8; 12]);

impl AssetVersion {
    /// Calcula a versão de um conteúdo uma única vez.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self::from_digest(&digest(bytes))
    }

    /// Calcula a versão a partir do SHA-256 já observado no storage/upload.
    ///
    /// O hash é o da representação completa; o consumidor não o reescreve nem
    /// recalcula ao servir cada range.
    #[must_use]
    pub fn from_digest(hash: &[u8; 32]) -> Self {
        let prefix = hex::encode(hash.get(..6).unwrap_or_default());
        let bytes = <[u8; 12]>::try_from(prefix.as_bytes()).unwrap_or([b'0'; 12]);
        Self(bytes)
    }

    /// Prefixo pronto para `?v=`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.0).map_or("000000000000", |value| value)
    }

    /// URL canônica do asset: substitui qualquer `v=` anterior pelo hash atual.
    #[must_use]
    pub fn versioned_url(&self, url: &str) -> String {
        let (without_fragment, fragment) = url.split_once('#').unwrap_or((url, ""));
        let (base, query) = without_fragment
            .split_once('?')
            .unwrap_or((without_fragment, ""));
        let mut out = String::with_capacity(
            base.len()
                .saturating_add(query.len())
                .saturating_add(fragment.len())
                .saturating_add(16),
        );
        out.push_str(base);
        out.push('?');
        let mut separator = false;
        for part in query.split('&') {
            if part.is_empty() || part.starts_with("v=") {
                continue;
            }
            if separator {
                out.push('&');
            }
            out.push_str(part);
            separator = true;
        }
        if separator {
            out.push('&');
        }
        out.push_str("v=");
        out.push_str(self.as_str());
        if !fragment.is_empty() {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }
}

impl fmt::Display for AssetVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// O `ETag` não duplica `commons_auy::spec::digest`: o commons entrega os bytes
/// do hash; aqui vive o validador HTTP (forte, aspas, corte a 16 bytes).
/// Representação imutável de um asset, selada uma vez.
///
/// O `ETag` é o hash do conteúdo: o mesmo byte sempre gera a mesma identidade, e
/// a URL com esse hash pode ser cacheada para sempre.
#[derive(Clone, Debug)]
pub struct Asset {
    bytes: Bytes,
    version: AssetVersion,
    etag: ETag,
    etag_header: HeaderValue,
    repr_digest: HeaderValue,
    content_type: HeaderValue,
    last_modified: Option<HeaderValue>,
    #[cfg(feature = "axum-adapter")]
    last_modified_epoch: Option<u64>,
    length_header: HeaderValue,
    unsatisfiable_range_header: HeaderValue,
}

impl Asset {
    /// Sela o asset: hash do conteúdo vira `ETag` forte.
    ///
    /// O hash é calculado uma vez, aqui: construa no boot e guarde no manifesto,
    /// nunca por requisição.
    ///
    /// # Errors
    ///
    /// Devolve erro quando `content_type` não é um valor de header válido.
    pub fn new(
        bytes: impl Into<Bytes>,
        content_type: &str,
        last_modified: Option<SystemTime>,
    ) -> Result<Self, RouteError> {
        let bytes = bytes.into();
        let hash = digest(&bytes);
        let version = AssetVersion::from_digest(&hash);
        let repr_digest = header_value(&format!("sha-256=:{}:", base64_standard(&hash)))?;
        let etag = ETag::strong(hex::encode(hash.get(..16).unwrap_or(&hash)))?;
        let etag_header = header_value(&format!("\"{}\"", etag.opaque()))?;
        let content_type = header_value(content_type).map_err(|_| RouteError::InvalidRequest {
            reason: "content-type de asset inválido",
        })?;
        #[cfg(feature = "axum-adapter")]
        let last_modified_epoch = last_modified
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|elapsed| elapsed.as_secs());
        let last_modified = last_modified
            .map(httpdate::fmt_http_date)
            .map(|text| header_value(&text))
            .transpose()?;
        let length_header = HeaderValue::try_from(bytes.len().to_string()).map_err(|_| {
            RouteError::InvalidRequest {
                reason: "comprimento de asset inválido",
            }
        })?;
        let unsatisfiable_range_header = header_value(&format!("bytes */{}", bytes.len()))?;
        Ok(Self {
            bytes,
            version,
            etag,
            etag_header,
            repr_digest,
            content_type,
            last_modified,
            #[cfg(feature = "axum-adapter")]
            last_modified_epoch,
            length_header,
            unsatisfiable_range_header,
        })
    }

    /// Tamanho em bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Se não tem conteúdo.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Identidade forte do conteúdo.
    #[must_use]
    pub const fn etag(&self) -> &ETag {
        &self.etag
    }

    /// O `ETag` já formatado como valor de header (com quotes).
    #[must_use]
    pub const fn etag_header(&self) -> &HeaderValue {
        &self.etag_header
    }

    /// `sha-256=:<base64>:` dos bytes completos, calculado no boot.
    #[must_use]
    pub const fn repr_digest(&self) -> &HeaderValue {
        &self.repr_digest
    }

    /// O `Content-Type` declarado.
    #[must_use]
    pub const fn content_type(&self) -> &HeaderValue {
        &self.content_type
    }

    /// O `Content-Length` do conteúdo inteiro, já formatado.
    #[must_use]
    pub const fn length_header(&self) -> &HeaderValue {
        &self.length_header
    }

    /// O `Last-Modified` declarado, já formatado.
    #[must_use]
    pub const fn last_modified(&self) -> Option<&HeaderValue> {
        self.last_modified.as_ref()
    }

    /// O `Content-Range` de `416`, já formatado com o tamanho total.
    #[must_use]
    pub const fn unsatisfiable_range_header(&self) -> &HeaderValue {
        &self.unsatisfiable_range_header
    }

    /// Fatia do conteúdo por intervalo fechado; zero-copy.
    #[must_use]
    pub fn slice(&self, start: u64, end: u64) -> Bytes {
        let start = usize::try_from(start).unwrap_or(usize::MAX);
        let end = usize::try_from(end).unwrap_or(usize::MAX);
        self.bytes
            .slice(start..(end.saturating_add(1)).min(self.bytes.len()))
    }

    /// O conteúdo inteiro; clonar é contagem de referência.
    #[must_use]
    pub fn bytes(&self) -> &Bytes {
        &self.bytes
    }

    /// Versão canônica do conteúdo, calculada em `Asset::new`.
    #[must_use]
    pub const fn version(&self) -> AssetVersion {
        self.version
    }

    /// Referência versionada para este conteúdo.
    #[must_use]
    pub fn versioned_url(&self, url: &str) -> String {
        self.version.versioned_url(url)
    }
}

fn header_value(text: &str) -> Result<HeaderValue, RouteError> {
    HeaderValue::try_from(text).map_err(|_| RouteError::InvalidRequest {
        reason: "valor de header inválido",
    })
}

const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_symbol(index: u8) -> char {
    char::from(*BASE64_ALPHABET.get(usize::from(index)).unwrap_or(&b'A'))
}

/// Base64 padrão sem dependência externa; usado só no boot e em `untrusted`.
pub fn base64_standard(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for chunk in bytes.chunks(3) {
        let mut values = chunk.iter().copied();
        let first = values.next().unwrap_or(0);
        let second = values.next().unwrap_or(0);
        let third = values.next().unwrap_or(0);
        out.push(base64_symbol(first >> 2));
        out.push(base64_symbol(((first & 0x03) << 4) | (second >> 4)));
        if chunk.len() > 1 {
            out.push(base64_symbol(((second & 0x0f) << 2) | (third >> 6)));
        }
        if chunk.len() > 2 {
            out.push(base64_symbol(third & 0x3f));
        } else {
            out.push('=');
        }
        if chunk.len() == 1 {
            out.push('=');
        }
    }
    out
}

/// Monta a resposta revalidada de um asset. O cache é parâmetro porque assets
/// montados são imutáveis e documentos de handler são revalidados.
#[cfg(feature = "axum-adapter")]
pub fn revalidated_response(
    asset: &Asset,
    method: &Method,
    headers: &HeaderMap,
    cache: &HeaderValue,
) -> Response {
    match evaluate_conditional_representation(
        method,
        headers,
        &asset.etag,
        asset.last_modified_epoch,
    ) {
        Conditional::NotModified => {
            let mut response = Response::new(Body::empty());
            *response.status_mut() = StatusCode::NOT_MODIFIED;
            document_headers(response.headers_mut(), asset, cache);
            response
        }
        Conditional::PreconditionFailed => RouteError::PreconditionFailed.into_response(),
        Conditional::Proceed => {
            let body = if *method == Method::HEAD {
                Body::empty()
            } else {
                Body::from(asset.bytes().clone())
            };
            let mut response = Response::new(body);
            let out = response.headers_mut();
            document_headers(out, asset, cache);
            out.insert(header::CONTENT_TYPE, asset.content_type().clone());
            out.insert(header::CONTENT_LENGTH, asset.length_header().clone());
            out.insert(
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            );
            response
        }
    }
}

#[cfg(feature = "axum-adapter")]
fn document_headers(out: &mut HeaderMap, asset: &Asset, cache: &HeaderValue) {
    out.insert(header::ETAG, asset.etag_header().clone());
    out.insert(REPR_DIGEST, asset.repr_digest().clone());
    out.insert(header::CACHE_CONTROL, cache.clone());
    if let Some(last_modified) = asset.last_modified() {
        out.insert(header::LAST_MODIFIED, last_modified.clone());
    }
}
