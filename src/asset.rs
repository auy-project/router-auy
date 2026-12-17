//! Assets estáticos por manifesto: a superfície imutável do router.
//!
//! Um asset é identificado por um caminho canônico e servido pelo hash do conteúdo:
//! `ETag` forte, cache imutável e `Range` de uma faixa. O manifesto é a única fonte
//! (chave -> asset): caminho desconhecido é 404 e nunca vira leitura de disco, então
//! `..` não tem como escapar de nada.
//!
//! Assets não são operações: não têm autoridade, handler, orçamento nem cookie. A
//! política é fixa e derivada do conteúdo, e por isso vivem em [`Routes::assets`]
//! e não no registry de operações.
//!
//! [`Routes::assets`]: crate::adapter::Routes::assets

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::SystemTime;

use bytes::Bytes;
use http::HeaderValue;
use sha2::Digest as _;

use crate::contract::ETag;
use crate::error::RouteError;

/// Chave canônica de um asset: caminho relativo ao prefixo montado.
///
/// Um segmento vazio, `.` ou `..`, barra inicial, barra invertida ou byte de
/// controle tornam a chave inválida.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AssetKey<'a>(&'a str);

impl<'a> AssetKey<'a> {
    /// Analisa um caminho já decodificado; fora das regras devolve `None`.
    #[must_use]
    pub fn try_new(path: &'a str) -> Option<Self> {
        if path.is_empty() || path.starts_with('/') {
            return None;
        }
        if path
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
        {
            return None;
        }
        if path
            .bytes()
            .any(|byte| byte == b'\\' || byte == 0 || byte < 0x20)
        {
            return None;
        }
        Some(Self(path))
    }

    /// O caminho como veio.
    #[must_use]
    pub const fn as_str(self) -> &'a str {
        self.0
    }
}

/// Decodifica os escapes `%XX` de um caminho.
///
/// Devolve emprestado o caminho sem `%` (o caso comum) e `None` para escape
/// inválido ou UTF-8 inválido.
#[must_use]
pub fn decode_path(raw: &str) -> Option<Cow<'_, str>> {
    if !raw.as_bytes().contains(&b'%') {
        return Some(Cow::Borrowed(raw));
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some((&current, tail)) = rest.split_first() {
        if current == b'%' {
            let (&high, tail) = tail.split_first()?;
            let (&low, tail) = tail.split_first()?;
            out.push(hex_digit(high)? << 4 | hex_digit(low)?);
            rest = tail;
        } else {
            out.push(current);
            rest = tail;
        }
    }
    String::from_utf8(out).ok().map(Cow::Owned)
}

const fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte.wrapping_sub(b'0')),
        b'a'..=b'f' => Some(byte.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Some(byte.wrapping_sub(b'A').wrapping_add(10)),
        _ => None,
    }
}

/// Representação imutável de um asset, selada uma vez.
///
/// O `ETag` é o hash do conteúdo: o mesmo byte sempre gera a mesma identidade, e
/// a URL com esse hash pode ser cacheada para sempre.
#[derive(Clone, Debug)]
pub struct Asset {
    bytes: Bytes,
    etag: ETag,
    etag_header: HeaderValue,
    content_type: HeaderValue,
    last_modified: Option<HeaderValue>,
    length_header: HeaderValue,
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
        let hash = sha2::Sha256::digest(&bytes);
        let etag = ETag::strong(hex::encode(hash.get(..16).unwrap_or(&hash)))?;
        let etag_header = header_value(&format!("\"{}\"", etag.opaque()))?;
        let content_type = header_value(content_type).map_err(|_| RouteError::InvalidRequest {
            reason: "content-type de asset inválido",
        })?;
        let last_modified = last_modified
            .map(httpdate::fmt_http_date)
            .map(|text| header_value(&text))
            .transpose()?;
        let length_header = HeaderValue::try_from(bytes.len().to_string()).map_err(|_| {
            RouteError::InvalidRequest {
                reason: "comprimento de asset inválido",
            }
        })?;
        Ok(Self {
            bytes,
            etag,
            etag_header,
            content_type,
            last_modified,
            length_header,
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
}

fn header_value(text: &str) -> Result<HeaderValue, RouteError> {
    HeaderValue::try_from(text).map_err(|_| RouteError::InvalidRequest {
        reason: "valor de header inválido",
    })
}

/// Fonte dos assets servidos: o manifesto, já selado no boot.
///
/// A implementação só consulta; nenhuma leitura de disco acontece por requisição.
pub trait AssetSource: Send + Sync + 'static {
    /// O asset da chave, se existir no manifesto.
    fn get(&self, key: &AssetKey<'_>) -> Option<Asset>;
}

impl AssetSource for BTreeMap<&'static str, Asset> {
    fn get(&self, key: &AssetKey<'_>) -> Option<Asset> {
        BTreeMap::get(self, key.as_str()).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_rejects_traversal_and_empty_segments() {
        assert!(AssetKey::try_new("app.css").is_some());
        assert!(AssetKey::try_new("css/app.css").is_some());
        assert!(AssetKey::try_new("../etc/passwd").is_none());
        assert!(AssetKey::try_new("css/../secret").is_none());
        assert!(AssetKey::try_new("css//app.css").is_none());
        assert!(AssetKey::try_new("/app.css").is_none());
        assert!(AssetKey::try_new("css\\app.css").is_none());
    }

    #[test]
    fn decode_is_borrowed_without_escapes() {
        let decoded = decode_path("css/app.css").expect("válido");
        assert!(matches!(decoded, Cow::Borrowed("css/app.css")));
        assert_eq!(decode_path("css%2Fapp.css").as_deref(), Some("css/app.css"));
        assert_eq!(decode_path("%2e%2e/secret").as_deref(), Some("../secret"));
        assert!(decode_path("%zz").is_none());
        assert!(decode_path("%ff").is_none());
    }

    #[test]
    fn etag_is_content_identity() {
        let one = Asset::new("body", "text/css", None).expect("asset");
        let same = Asset::new("body", "text/css", None).expect("asset");
        let other = Asset::new("body!", "text/css", None).expect("asset");
        assert_eq!(one.etag(), same.etag());
        assert_ne!(one.etag(), other.etag());
        assert!(one.etag_header().to_str().expect("ascii").starts_with('"'));
    }

    #[test]
    fn manifest_source_is_exact_match() {
        let mut manifest = BTreeMap::new();
        manifest.insert("app.css", Asset::new("x", "text/css", None).expect("asset"));
        let key = AssetKey::try_new("app.css").expect("chave");
        assert!(AssetSource::get(&manifest, &key).is_some());
        let key = AssetKey::try_new("app.js").expect("chave");
        assert!(AssetSource::get(&manifest, &key).is_none());
    }
}
