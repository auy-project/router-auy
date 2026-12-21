//! Manifesto de assets selado no boot.

use std::collections::BTreeMap;

use super::{Asset, AssetKey};

/// Fonte dos assets servidos: o manifesto, já selado no boot.
///
/// A implementação só consulta; nenhuma leitura de disco acontece por requisição.
pub trait AssetSource: Send + Sync + 'static {
    /// O asset da chave, se existir no manifesto.
    fn get(&self, key: &AssetKey<'_>) -> Option<&Asset>;
}

impl AssetSource for BTreeMap<&'static str, Asset> {
    fn get(&self, key: &AssetKey<'_>) -> Option<&Asset> {
        BTreeMap::get(self, key.as_str())
    }
}
