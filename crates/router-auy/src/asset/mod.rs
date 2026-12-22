//! Assets estáticos por manifesto: a superfície imutável do router.
//!
//! Um asset é identificado por um caminho canônico e servido pelo hash do conteúdo:
//! `ETag` forte, cache imutável e `Range` de uma faixa. O manifesto é a única fonte
//! (chave -> asset): caminho desconhecido é 404 e nunca vira leitura de disco, então
//! `..` não tem como escapar de nada.
//!
//! Assets não são operações: não têm autoridade, handler, orçamento nem cookie. A

pub(crate) mod decode;
pub(crate) mod digest;
#[cfg(feature = "axum-adapter")]
pub(crate) mod response;
pub(crate) mod source;
#[cfg(test)]
pub(crate) mod tests;

pub use decode::{AssetKey, decode_path};
pub use digest::{ASSET_CACHE, Asset, AssetVersion, versioned_cache};
pub use source::AssetSource;

#[cfg(feature = "axum-adapter")]
pub(crate) use digest::revalidated_response;
pub(crate) use digest::{REPR_DIGEST, base64_standard};
#[cfg(feature = "axum-adapter")]
pub(crate) use response::etag_matches;
