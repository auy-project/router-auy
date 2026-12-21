//! Chave canônica de asset e decodificação de escapes de caminho.

use std::borrow::Cow;

use commons_auy::auy_trace;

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
    auy_trace!(public, "route", "route.asset.decode_path", {
        decode_path_inner(raw)
    })
}

fn decode_path_inner(raw: &str) -> Option<Cow<'_, str>> {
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
