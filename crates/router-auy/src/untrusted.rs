//! Conteúdo de usuário: tipo detectado nos bytes e entrega isolada.
//!
//! O cliente declara nome, extensão e `Content-Type`; nada disso é confiável. O único tipo que
//! existe aqui é o detectado no servidor, e toda entrega sai com `nosniff`, CSP sandbox e
//! disposição explícita. A detecção é por magic bytes: ela não descarta polyglots nem malware, e
//! é por isso que o tipo detectado é o piso, não a prova final (ver `docs/design/06` do root).
//!
//! A allowlist decide **como** o conteúdo é entregue, não **se** o usuário pode enviá-lo:
//! documento e arquivo compactado viram download; só o que o navegador renderiza sem executar
//! script (imagem, áudio, vídeo) pode ser `inline`. Conteúdo ativo (`HTML`, `SVG`, `JS`) não tem
//! variante: a ausência do tipo é a recusa de servir algo que roda no contexto da origem.

use bytes::Bytes;
use commons_auy::{auy_trace, spec::digest};
use http::{HeaderValue, Response};

use crate::asset::base64_standard;

mod stream;

pub use stream::{Untrusted, serve_untrusted_stream};

/// Como a resposta entrega o conteúdo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    /// O navegador renderiza no próprio contexto (imagem, áudio, vídeo).
    Inline,
    /// Sempre download: o navegador nunca interpreta o arquivo.
    Attachment,
}

/// Tipo detectado pelos primeiros bytes, da allowlist fechada.
///
/// Não existe `Svg`, `Html` nem `Javascript`: formatos que carregam script não são servíveis por
/// [`serve_untrusted`], e a ausência do variante é a garantia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedType {
    /// `image/png`.
    Png,
    /// `image/jpeg`.
    Jpeg,
    /// `image/webp`.
    Webp,
    /// `image/avif`.
    Avif,
    /// `image/gif`.
    Gif,
    /// `video/mp4` (família `ftyp` que não é AVIF).
    Mp4,
    /// `video/webm` (container EBML, inclusive Matroska).
    Webm,
    /// `audio/mpeg`.
    Mp3,
    /// `audio/ogg`.
    Ogg,
    /// `application/pdf`.
    Pdf,
    /// `application/zip` (inclui ODF, DOCX e XLSX, que são containers zip).
    Zip,
}

impl DetectedType {
    /// Detecta pelo cabeçalho binário; `None` para qualquer outro conteúdo.
    ///
    /// A leitura é só do prefixo: o conteúdo inteiro nunca é copiado para decidir.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        auy_trace!(public, "route", "route.untrusted.detect_type", {
            Self::from_bytes_inner(bytes)
        })
    }

    fn from_bytes_inner(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(Self::Png);
        }
        if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            return Some(Self::Jpeg);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(Self::Gif);
        }
        if bytes.starts_with(b"%PDF-") {
            return Some(Self::Pdf);
        }
        if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
            return Some(Self::Zip);
        }
        if bytes.starts_with(b"OggS") {
            return Some(Self::Ogg);
        }
        if bytes.starts_with(b"ID3") {
            return Some(Self::Mp3);
        }
        if bytes.starts_with(b"\x1A\x45\xDF\xA3") {
            return Some(Self::Webm);
        }
        if let Some([0xff, second]) = bytes.get(..2)
            && second & 0xe0 == 0xe0
        {
            return Some(Self::Mp3);
        }
        let head = bytes.get(..12)?;
        if head.starts_with(b"RIFF") && head.get(8..12).is_some_and(|id| id.starts_with(b"WEBP")) {
            return Some(Self::Webp);
        }
        if head.get(4..8).is_some_and(|kind| kind.starts_with(b"ftyp")) {
            return if head
                .get(8..12)
                .is_some_and(|brand| brand.starts_with(b"avif") || brand.starts_with(b"avis"))
            {
                Some(Self::Avif)
            } else {
                Some(Self::Mp4)
            };
        }
        None
    }

    /// Como o conteúdo é entregue: só mídia renderizável sem script é `inline`.
    #[must_use]
    pub const fn disposition(self) -> Disposition {
        match self {
            Self::Png
            | Self::Jpeg
            | Self::Webp
            | Self::Avif
            | Self::Gif
            | Self::Mp4
            | Self::Webm
            | Self::Mp3
            | Self::Ogg => Disposition::Inline,
            Self::Pdf | Self::Zip => Disposition::Attachment,
        }
    }

    /// O tipo é imagem raster (renderizável como imagem)?
    #[must_use]
    pub const fn is_raster_image(self) -> bool {
        matches!(
            self,
            Self::Png | Self::Jpeg | Self::Webp | Self::Avif | Self::Gif
        )
    }

    /// `Content-Type` canônico do tipo detectado.
    #[must_use]
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Avif => "image/avif",
            Self::Gif => "image/gif",
            Self::Mp4 => "video/mp4",
            Self::Webm => "video/webm",
            Self::Mp3 => "audio/mpeg",
            Self::Ogg => "audio/ogg",
            Self::Pdf => "application/pdf",
            Self::Zip => "application/zip",
        }
    }

    /// Extensão canônica: a única que o nome de armazenamento pode ter.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Gif => "gif",
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
            Self::Mp3 => "mp3",
            Self::Ogg => "ogg",
            Self::Pdf => "pdf",
            Self::Zip => "zip",
        }
    }
}

/// Nome de download sanitizado: último segmento, ASCII seguro, extensão do tipo detectado.
///
/// O nome do cliente vira só metadado: `..`, barra, aspas, controle e RTLO não sobrevivem.
#[must_use]
pub(super) fn safe_filename(name: Option<&str>, detected: DetectedType) -> String {
    auy_trace!(internal, "route", "route.untrusted.safe_filename", {
        safe_filename_inner(name, detected)
    })
}

fn safe_filename_inner(name: Option<&str>, detected: DetectedType) -> String {
    let segment = name
        .unwrap_or_default()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default();
    let stem = segment.rsplit_once('.').map_or(segment, |(stem, _)| stem);
    let mut clean = stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .skip_while(|c| *c == '.')
        .collect::<String>();
    clean.truncate(80);
    if clean.is_empty() {
        clean.push_str("download");
    }
    clean.push('.');
    clean.push_str(detected.extension());
    clean
}

/// Resposta isolada para conteúdo de usuário.
///
/// Headers fixos: `nosniff`, `default-src 'none'; sandbox`, `private, no-store`,
/// `Content-Type` do tipo detectado e `Content-Disposition` explícita (de
/// [`DetectedType::disposition`]). O nome do cliente só aparece sanitizado.
#[must_use]
pub fn serve_untrusted(
    bytes: Bytes,
    detected: DetectedType,
    name: Option<&str>,
) -> Response<Bytes> {
    let repr_digest = format!("sha-256=:{}:", base64_standard(&digest(&bytes)));
    let repr_digest = HeaderValue::from_str(&repr_digest).ok();
    let mut meta = Untrusted::new(detected)
        .with_name(name)
        .with_repr_digest(repr_digest.as_ref());
    if let Ok(length) = u64::try_from(bytes.len()) {
        meta = meta.with_length(length);
    }
    meta.response(bytes)
}

/// Converte a resposta isolada para a superfície do router, pronta para o handler.
///
/// É a única forma de entregar conteúdo de usuário: a política de headers vem de
/// [`serve_untrusted`] e não é reescolhida aqui.
#[cfg(feature = "axum-adapter")]
#[must_use]
pub fn untrusted_file(
    bytes: Bytes,
    detected: DetectedType,
    name: Option<&str>,
) -> crate::adapter::Response {
    let (parts, body) = serve_untrusted(bytes, detected, name).into_parts();
    crate::adapter::Response::from_parts(parts, crate::adapter::Body::from(body))
}

#[cfg(test)]
mod tests {
    use http::StatusCode;
    use http::header::{
        CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
        X_CONTENT_TYPE_OPTIONS,
    };

    use super::*;
    use crate::asset::REPR_DIGEST;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";
    const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0rest";
    const WEBP: &[u8] = b"RIFF\x00\x00\x00\x00WEBPrest";
    const AVIF: &[u8] = b"\x00\x00\x00\x20ftypavifrest";
    const MP4: &[u8] = b"\x00\x00\x00\x20ftypisomrest";
    const GIF: &[u8] = b"GIF89arest";
    const WEBM: &[u8] = b"\x1A\x45\xDF\xA3\x9F\x42\x82\x84webmrest";
    const MP3_ID3: &[u8] = b"ID3\x04rest";
    const MP3_SYNC: &[u8] = b"\xFF\xFB\x90\x00rest";
    const OGG: &[u8] = b"OggSrest";
    const PDF: &[u8] = b"%PDF-1.7 rest";
    const ZIP: &[u8] = b"PK\x03\x04rest";

    #[test]
    fn stream_response_keeps_metadata_without_recomputing() {
        let digest = HeaderValue::from_static("sha-256=:abc:");
        let response = serve_untrusted_stream(
            Bytes::from_static(PNG),
            DetectedType::Png,
            Some("foto.png"),
            Some(17),
            Some(&digest),
        );
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[CONTENT_LENGTH], "17");
        assert_eq!(response.headers()[REPR_DIGEST], digest);
        assert_eq!(response.headers()[CONTENT_TYPE], "image/png");
        assert_eq!(
            response.headers()[CONTENT_DISPOSITION],
            "inline; filename=\"foto.png\""
        );
    }

    #[test]
    fn magic_bytes_are_the_only_source_of_type() {
        for (bytes, expected) in [
            (PNG, DetectedType::Png),
            (JPEG, DetectedType::Jpeg),
            (WEBP, DetectedType::Webp),
            (AVIF, DetectedType::Avif),
            (MP4, DetectedType::Mp4),
            (GIF, DetectedType::Gif),
            (WEBM, DetectedType::Webm),
            (MP3_ID3, DetectedType::Mp3),
            (MP3_SYNC, DetectedType::Mp3),
            (OGG, DetectedType::Ogg),
            (PDF, DetectedType::Pdf),
            (ZIP, DetectedType::Zip),
        ] {
            assert_eq!(DetectedType::from_bytes(bytes), Some(expected));
        }
    }

    #[test]
    fn active_content_has_no_variant() {
        assert_eq!(
            DetectedType::from_bytes(b"<html><script>alert(1)</script>"),
            None
        );
        assert_eq!(
            DetectedType::from_bytes(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
            None
        );
        assert_eq!(DetectedType::from_bytes(b"plain text"), None);
        assert_eq!(DetectedType::from_bytes(b"\x89PN"), None);
    }

    #[test]
    fn documents_download_and_media_is_inline() {
        let png = serve_untrusted(Bytes::from_static(PNG), DetectedType::Png, Some("foto.png"));
        assert_eq!(png.headers()[CONTENT_TYPE], "image/png");
        assert_eq!(png.headers()[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(
            png.headers()[CONTENT_SECURITY_POLICY],
            "default-src 'none'; sandbox"
        );
        assert!(
            png.headers()[REPR_DIGEST]
                .to_str()
                .expect("ascii")
                .starts_with("sha-256=:")
        );
        assert_eq!(png.headers()[CACHE_CONTROL], "private, no-store");
        assert_eq!(
            png.headers()[CONTENT_DISPOSITION],
            "inline; filename=\"foto.png\""
        );
        for (bytes, detected) in [
            (MP4, DetectedType::Mp4),
            (WEBM, DetectedType::Webm),
            (MP3_ID3, DetectedType::Mp3),
            (OGG, DetectedType::Ogg),
        ] {
            let response = serve_untrusted(Bytes::from_static(bytes), detected, None);
            assert!(
                response.headers()[CONTENT_DISPOSITION]
                    .to_str()
                    .unwrap_or_default()
                    .starts_with("inline"),
                "{detected:?}"
            );
        }
        for (bytes, detected) in [(PDF, DetectedType::Pdf), (ZIP, DetectedType::Zip)] {
            let response = serve_untrusted(Bytes::from_static(bytes), detected, None);
            assert!(
                response.headers()[CONTENT_DISPOSITION]
                    .to_str()
                    .unwrap_or_default()
                    .starts_with("attachment"),
                "{detected:?}"
            );
        }
        let pdf = serve_untrusted(Bytes::from_static(PDF), DetectedType::Pdf, None);
        assert_eq!(pdf.headers()[CONTENT_TYPE], "application/pdf");
        assert_eq!(
            pdf.headers()[CONTENT_DISPOSITION],
            "attachment; filename=\"download.pdf\""
        );
    }

    #[test]
    fn client_name_is_sanitized_and_extension_comes_from_detected_type() {
        let response = serve_untrusted(
            Bytes::from_static(PNG),
            DetectedType::Png,
            Some("../../invoice_\u{202e}gnp.exe"),
        );
        let disposition = response.headers()[CONTENT_DISPOSITION]
            .to_str()
            .expect("ascii");
        assert_eq!(disposition, "inline; filename=\"invoice_gnp.png\"");
    }

    #[test]
    fn hostile_characters_never_reach_the_header() {
        let response = serve_untrusted(
            Bytes::from_static(PDF),
            DetectedType::Pdf,
            Some("a\"b\r\nSet-Cookie: x=1;c.pdf"),
        );
        let disposition = response.headers()[CONTENT_DISPOSITION]
            .to_str()
            .expect("ascii");
        assert_eq!(disposition, "attachment; filename=\"abSet-Cookiex1c.pdf\"");
    }
}
