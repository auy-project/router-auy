//! Plano de cache e política de cookie de sessão.

use std::time::Duration;

use crate::asset::AssetVersion;

use super::{LONG_CACHE_THRESHOLD_SECS, Visibility};

const IMMUTABLE_MAX_AGE: Duration = Duration::from_hours(8_760);

/// Plano de cache declarado.
///
/// A visibilidade vem de `commons_auy::cache::CacheClass`, reexportada no topo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CachePlan {
    pub(crate) visibility: Visibility,
    pub(crate) max_age: Option<Duration>,
    pub(crate) s_maxage: Option<Duration>,
    pub(crate) immutable: bool,
    pub(crate) cache_version: Option<AssetVersion>,
    pub(crate) version: &'static str,
    pub(crate) last_modified: Option<u64>,
}

impl CachePlan {
    /// Resposta privada sem prazo.
    pub const PRIVATE: Self = Self {
        visibility: Visibility::Private,
        max_age: None,
        s_maxage: None,
        immutable: false,
        cache_version: None,
        version: "1",
        last_modified: None,
    };

    /// Resposta que não pode ser armazenada.
    pub const NO_STORE: Self = Self {
        visibility: Visibility::NoStore,
        max_age: None,
        s_maxage: None,
        immutable: false,
        cache_version: None,
        version: "1",
        last_modified: None,
    };

    /// Asset imutável com prazo canônico de um ano: exige o hash canônico do conteúdo.
    #[must_use]
    pub const fn asset(cache_version: AssetVersion) -> Self {
        Self {
            visibility: Visibility::Public,
            max_age: Some(IMMUTABLE_MAX_AGE),
            s_maxage: Some(IMMUTABLE_MAX_AGE),
            immutable: true,
            cache_version: Some(cache_version),
            version: "asset",
            last_modified: None,
        }
    }

    /// Público sem hash: aceita no máximo um dia.
    ///
    /// O `assert!` falha na avaliação constante acima de 86400 s; para prazo
    /// longo com garantia de invalidação use [`Self::versioned`] ou [`Self::asset`]
    /// com [`AssetVersion`].
    #[must_use]
    pub const fn public(max_age: Duration, version: &'static str) -> Self {
        assert!(
            max_age.as_secs() <= LONG_CACHE_THRESHOLD_SECS,
            "cache acima de 1 dia exige CachePlan::versioned(..., AssetVersion)"
        );
        Self {
            visibility: Visibility::Public,
            max_age: Some(max_age),
            s_maxage: None,
            immutable: false,
            cache_version: None,
            version,
            last_modified: None,
        }
    }

    /// Público com prazo superior a um dia: exige o hash canônico do conteúdo.
    ///
    /// Mantém revalidação; para o preset canônico de um ano imutável use [`Self::asset`].
    #[must_use]
    pub const fn versioned(max_age: Duration, cache_version: AssetVersion) -> Self {
        assert!(
            max_age.as_secs() > LONG_CACHE_THRESHOLD_SECS,
            "CachePlan::versioned exige prazo superior a 1 dia"
        );
        Self {
            visibility: Visibility::Public,
            max_age: Some(max_age),
            s_maxage: None,
            immutable: false,
            cache_version: Some(cache_version),
            version: "asset",
            last_modified: None,
        }
    }

    /// Acrescenta `Last-Modified` sem expor os campos do plano.
    #[must_use]
    pub const fn with_last_modified(mut self, seconds: u64) -> Self {
        self.last_modified = Some(seconds);
        self
    }
}

/// Política de `SameSite`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SameSite {
    /// `Lax`.
    Lax,
    /// `Strict`.
    Strict,
    /// `None` (exige `Secure`).
    None,
}

/// Política de cookie declarado na resposta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CookiePolicy {
    /// Nome, com prefixo `__Host-` quando possível.
    pub name: &'static str,
    /// Path.
    pub path: &'static str,
    /// `SameSite`.
    pub same_site: SameSite,
    /// `Secure`.
    pub secure: bool,
    /// `HttpOnly`.
    pub http_only: bool,
    /// Prazo máximo permitido em `Max-Age`; `None` só aceita cookie de sessão
    /// (ou `Max-Age=0` para deleção).
    pub max_age: Option<Duration>,
}

impl CookiePolicy {
    /// Sem cookie.
    pub const NONE: Self = Self {
        name: "",
        path: "/",
        same_site: SameSite::Lax,
        secure: true,
        http_only: true,
        max_age: None,
    };

    /// Cookie de sessão `__Host-` no path raiz.
    #[must_use]
    pub const fn session(name: &'static str) -> Self {
        Self {
            name,
            path: "/",
            same_site: SameSite::Lax,
            secure: true,
            http_only: true,
            max_age: None,
        }
    }

    /// Cookie transitório `__Host-` com prazo máximo em `Max-Age`.
    ///
    /// O handler pode setar `Max-Age` entre `0` (deleção) e `max_age`; a
    /// política recusa `Expires` sem `Max-Age` para não depender de relógio.
    #[must_use]
    pub const fn transient(name: &'static str, max_age: Duration) -> Self {
        Self {
            name,
            path: "/",
            same_site: SameSite::Lax,
            secure: true,
            http_only: true,
            max_age: Some(max_age),
        }
    }

    /// Se não há cookie declarado.
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.name.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::CachePlan;
    use crate::asset::AssetVersion;
    use crate::policy::cache_control;

    #[test]
    fn asset_plan_is_one_year_immutable_with_a_canonical_version() {
        let version = AssetVersion::from_bytes(b"conteudo versionado");
        let header = cache_control(CachePlan::asset(version));
        assert!(header.contains("max-age=31536000"), "{header}");
        assert!(header.contains("immutable"), "{header}");
    }

    #[test]
    fn public_plan_is_capped_at_one_day_without_a_version() {
        let header = cache_control(CachePlan::public(Duration::from_hours(24), "v1"));
        assert!(header.contains("max-age=86400"), "{header}");
        assert!(!header.contains("immutable"), "{header}");
    }
}
