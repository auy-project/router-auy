//! Arquivos especiais: registro fechado de paths canônicos servidos pelo router.
//!
//! `robots.txt`, `sitemap.xml`, `/.well-known/security.txt` e companhia não são páginas nem
//! assets de aplicação: são recursos HTTP em caminhos fixados por especificação, cada um com
//! `Content-Type` próprio, cache revalidável e possibilidade de colisão. O registro mora aqui
//! porque o router já é a autoridade sobre o espaço de URLs; os bytes vêm do build, nunca de
//! leitura de disco por requisição.
//!
//! O router é dono do **path, do registro e do serving**. Ele não é dono do conteúdo: quem tem o
//! dado gera os bytes (o root `auy` no `gen`, ou o app declarando o arquivo).

use bytes::Bytes;
use commons_auy::auy_trace_result;
use http::HeaderValue;

use crate::contract::OperationId;
use crate::error::RouteError;
use crate::registry::RouteRegistry;

/// Caminho especial conhecido: o enum é a allowlist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum SpecialPath {
    /// `/robots.txt`.
    RobotsTxt,
    /// `/sitemap.xml`.
    SitemapXml,
    /// `/.well-known/security.txt`.
    SecurityTxt,
    /// `/.well-known/agents.json`.
    AgentsJson,
    /// `/.well-known/mcp.json`.
    McpJson,
    /// `/.well-known/tdmrep.json`.
    TdmrepJson,
    /// `/.well-known/carbon.txt`.
    CarbonTxt,
    /// `/llms.txt`.
    LlmsTxt,
    /// `/llms-full.txt`.
    LlmsFullTxt,
    /// `/ai.txt`.
    AiTxt,
    /// `/brand.txt`.
    BrandTxt,
    /// `/ads.txt`.
    AdsTxt,
    /// `/app-ads.txt`.
    AppAdsTxt,
    /// `/humans.txt`.
    HumansTxt,
    /// `/manifest.webmanifest`.
    ManifestWebmanifest,
    /// `/opensearch.xml`.
    OpensearchXml,
}

impl SpecialPath {
    /// Caminho HTTP canônico.
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::RobotsTxt => "/robots.txt",
            Self::SitemapXml => "/sitemap.xml",
            Self::SecurityTxt => "/.well-known/security.txt",
            Self::AgentsJson => "/.well-known/agents.json",
            Self::McpJson => "/.well-known/mcp.json",
            Self::TdmrepJson => "/.well-known/tdmrep.json",
            Self::CarbonTxt => "/.well-known/carbon.txt",
            Self::LlmsTxt => "/llms.txt",
            Self::LlmsFullTxt => "/llms-full.txt",
            Self::AiTxt => "/ai.txt",
            Self::BrandTxt => "/brand.txt",
            Self::AdsTxt => "/ads.txt",
            Self::AppAdsTxt => "/app-ads.txt",
            Self::HumansTxt => "/humans.txt",
            Self::ManifestWebmanifest => "/manifest.webmanifest",
            Self::OpensearchXml => "/opensearch.xml",
        }
    }

    /// `Content-Type` fixado pelo path; extensão do request nunca decide.
    #[must_use]
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::RobotsTxt
            | Self::SecurityTxt
            | Self::CarbonTxt
            | Self::AiTxt
            | Self::BrandTxt
            | Self::AdsTxt
            | Self::AppAdsTxt
            | Self::HumansTxt => "text/plain; charset=utf-8",
            Self::SitemapXml => "application/xml; charset=utf-8",
            Self::AgentsJson | Self::McpJson | Self::TdmrepJson => "application/json",
            Self::LlmsTxt | Self::LlmsFullTxt => "text/markdown; charset=utf-8",
            Self::ManifestWebmanifest => "application/manifest+json",
            Self::OpensearchXml => "application/opensearchdescription+xml",
        }
    }

    /// Se o path pertence ao namespace `/.well-known/` (RFC 8615).
    #[must_use]
    pub const fn is_well_known(self) -> bool {
        matches!(
            self,
            Self::SecurityTxt
                | Self::AgentsJson
                | Self::McpJson
                | Self::TdmrepJson
                | Self::CarbonTxt
        )
    }
}

/// Arquivo projetado do `RouteRegistry` no build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OperationsFile {
    /// `robots.txt`: `Disallow` das operações autenticadas de path concreto + `Sitemap`.
    Robots,
    /// `sitemap.xml`: operações `INDEXABLE` de path concreto, em URL absoluta.
    Sitemap,
    /// `agents.json`: operações como ferramentas para agentes.
    AgentsJson,
    /// `mcp.json`: operações como ferramentas MCP.
    McpJson,
}

/// De onde vêm os bytes do arquivo especial.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum SpecialSource {
    /// Bytes declarados pelo app ou pelo `gen` do root.
    Declared(Bytes),
    /// Projeção do registry, feita uma vez no boot.
    Operations(OperationsFile),
}

/// Entrada do registro de arquivos especiais.
#[derive(Clone, Debug)]
pub struct SpecialFile {
    path: SpecialPath,
    source: SpecialSource,
}

impl SpecialFile {
    /// Arquivo com bytes declarados.
    #[must_use]
    pub fn declared(path: SpecialPath, bytes: impl Into<Bytes>) -> Self {
        Self {
            path,
            source: SpecialSource::Declared(bytes.into()),
        }
    }

    /// `robots.txt` derivado do registry.
    #[must_use]
    pub const fn robots() -> Self {
        Self {
            path: SpecialPath::RobotsTxt,
            source: SpecialSource::Operations(OperationsFile::Robots),
        }
    }

    /// `sitemap.xml` derivado do registry.
    #[must_use]
    pub const fn sitemap() -> Self {
        Self {
            path: SpecialPath::SitemapXml,
            source: SpecialSource::Operations(OperationsFile::Sitemap),
        }
    }

    /// `agents.json` derivado do registry.
    #[must_use]
    pub const fn agents_json() -> Self {
        Self {
            path: SpecialPath::AgentsJson,
            source: SpecialSource::Operations(OperationsFile::AgentsJson),
        }
    }

    /// `mcp.json` derivado do registry.
    #[must_use]
    pub const fn mcp_json() -> Self {
        Self {
            path: SpecialPath::McpJson,
            source: SpecialSource::Operations(OperationsFile::McpJson),
        }
    }

    /// Path servido.
    #[must_use]
    pub const fn path(&self) -> SpecialPath {
        self.path
    }
}

/// Cache de arquivo especial: revalidação curta, nunca `immutable` em path fixo.
pub const SPECIAL_CACHE: HeaderValue = HeaderValue::from_static("public, max-age=300");

/// Identidade de registro do arquivo especial; não é operação do app.
pub const SPECIAL_OPERATION: OperationId = OperationId::from_static("special_file");

/// Entrada compilada: path fixo com o asset selado.
pub type CompiledSpecial = (SpecialPath, crate::asset::Asset);

/// Compila o registro: gera os bytes uma vez e recusa duplicata.
pub fn compile(
    files: Vec<SpecialFile>,
    registry: &RouteRegistry,
    canonical_origin: Option<&'static str>,
) -> Result<Vec<CompiledSpecial>, RouteError> {
    auy_trace_result!(public, "route", "route.special.compile", {
        compile_inner(files, registry, canonical_origin)
    })
}

fn compile_inner(
    files: Vec<SpecialFile>,
    registry: &RouteRegistry,
    canonical_origin: Option<&'static str>,
) -> Result<Vec<CompiledSpecial>, RouteError> {
    let mut seen = std::collections::BTreeSet::new();
    for file in &files {
        if !seen.insert(file.path) {
            return Err(RouteError::UnsafeManifest {
                reason: "arquivo especial duplicado",
            });
        }
    }
    let declared_paths = seen;
    let mut out = Vec::with_capacity(files.len());
    for file in files {
        let bytes = match &file.source {
            SpecialSource::Declared(bytes) => bytes.clone(),
            SpecialSource::Operations(kind) => {
                generate(*kind, registry, canonical_origin, &declared_paths)?
            }
        };
        let asset = crate::asset::Asset::new(bytes, file.path.media_type(), None)?;
        out.push((file.path, asset));
    }
    Ok(out)
}

/// Bytes do arquivo projetado do registry.
fn generate(
    kind: OperationsFile,
    registry: &RouteRegistry,
    canonical_origin: Option<&'static str>,
    declared_paths: &std::collections::BTreeSet<SpecialPath>,
) -> Result<Bytes, RouteError> {
    match kind {
        OperationsFile::Robots => {
            let mut text = String::from("User-agent: *\nAllow: /\n");
            for entry in registry.entries() {
                if entry.auth() == crate::contract::AuthRequirement::Authenticated
                    && !entry.path().contains(['{', '*'])
                {
                    text.push_str("Disallow: ");
                    text.push_str(entry.path());
                    text.push('\n');
                }
            }
            if let Some(origin) = canonical_origin
                && declared_paths.contains(&SpecialPath::SitemapXml)
            {
                text.push_str("Sitemap: ");
                text.push_str(origin);
                text.push_str("/sitemap.xml\n");
            }
            Ok(Bytes::from(text))
        }
        OperationsFile::Sitemap => {
            let origin = canonical_origin.ok_or(RouteError::UnsafeManifest {
                reason: "sitemap exige origem canônica",
            })?;
            let mut text = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
            );
            for entry in registry.entries() {
                if entry.indexable() && !entry.path().contains(['{', '*']) {
                    text.push_str("  <url><loc>");
                    text.push_str(&xml_escape(&format!("{origin}{}", entry.path())));
                    text.push_str("</loc></url>\n");
                }
            }
            text.push_str("</urlset>\n");
            Ok(Bytes::from(text))
        }
        OperationsFile::AgentsJson | OperationsFile::McpJson => {
            let mut operations = Vec::new();
            for entry in registry.entries() {
                if !entry.origins().allowed().is_empty() || entry.effect().requires_confirmation() {
                    continue;
                }
                operations.push(serde_json::json!({
                    "operation": entry.op().as_str(),
                    "method": entry.method().as_str(),
                    "path": entry.path(),
                    "auth": match entry.auth() {
                        crate::contract::AuthRequirement::Public => "public",
                        crate::contract::AuthRequirement::Authenticated => "authenticated",
                    },
                    "effect": match entry.effect() {
                        crate::contract::EffectClass::ReadOnly => "read",
                        crate::contract::EffectClass::Mutating => "mutate",
                        crate::contract::EffectClass::Consequential => "consequential",
                    },
                    "requires_confirmation": entry.effect().requires_confirmation(),
                }));
            }
            let document = serde_json::json!({
                "origin": canonical_origin,
                "operations": operations,
            });
            serde_json::to_vec(&document)
                .map(Bytes::from)
                .map_err(|_| RouteError::UnsafeManifest {
                    reason: "json de arquivo especial inválido",
                })
        }
    }
}

/// Escapa texto para conteúdo XML.
fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use http::Method;

    use super::*;
    use crate::contract::{AuthRequirement, EffectClass, PathParams, RouteSpec, sealed::Sealed};
    use crate::registry::RouteEntry;

    #[derive(serde::Deserialize)]
    struct Params;

    impl PathParams for Params {
        const PATH: &'static str = "/page";
        fn to_uri(&self) -> http::Uri {
            http::Uri::from_static("/page")
        }
    }

    impl Sealed for Params {}

    struct Page;

    impl Sealed for Page {}

    impl RouteSpec for Page {
        const OP: OperationId = OperationId::from_static("page");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        const INDEXABLE: bool = true;
        type Params = Params;
        type Body = ();
        type Query = ();
        type Output = http::Response<crate::contract::EmptyBody>;
    }

    fn registry() -> RouteRegistry {
        RouteRegistry::build(vec![RouteEntry::from_spec::<Page>().expect("entry")]).expect("reg")
    }

    #[test]
    fn sitemap_projects_indexable_operations() {
        let files = compile(
            vec![SpecialFile::sitemap()],
            &registry(),
            Some("https://example.com"),
        )
        .expect("compile");
        let text = String::from_utf8(files[0].1.bytes().to_vec()).expect("utf8");
        assert!(text.contains("<loc>https://example.com/page</loc>"));
    }

    #[test]
    fn sitemap_requires_origin() {
        assert!(compile(vec![SpecialFile::sitemap()], &registry(), None).is_err());
    }

    #[test]
    fn duplicate_special_path_fails_boot() {
        let error = compile(
            vec![
                SpecialFile::declared(SpecialPath::LlmsTxt, "a"),
                SpecialFile::declared(SpecialPath::LlmsTxt, "b"),
            ],
            &registry(),
            None,
        )
        .expect_err("duplicate");
        assert!(matches!(error, RouteError::UnsafeManifest { .. }));
    }

    #[test]
    fn media_type_is_fixed_by_path() {
        assert_eq!(
            SpecialPath::RobotsTxt.media_type(),
            "text/plain; charset=utf-8"
        );
        assert_eq!(
            SpecialPath::SitemapXml.media_type(),
            "application/xml; charset=utf-8"
        );
        assert!(SpecialPath::SecurityTxt.is_well_known());
        assert!(!SpecialPath::RobotsTxt.is_well_known());
    }
    #[test]
    fn agents_json_excludes_restricted_and_consequential_operations() {
        macro_rules! op {
            ($params:ident, $name:ident, $path:literal, $id:literal, $effect:expr, $origins:expr) => {
                #[derive(serde::Deserialize)]
                struct $params;

                impl PathParams for $params {
                    const PATH: &'static str = $path;
                    fn to_uri(&self) -> http::Uri {
                        http::Uri::from_static($path)
                    }
                }
                impl Sealed for $params {}

                struct $name;
                impl Sealed for $name {}
                impl RouteSpec for $name {
                    const OP: OperationId = OperationId::from_static($id);
                    const METHOD: Method = Method::GET;
                    const AUTH: AuthRequirement = AuthRequirement::Public;
                    const EFFECT: EffectClass = $effect;
                    const ORIGINS: crate::contract::OriginPolicy = $origins;
                    type Params = $params;
                    type Body = ();
                    type Query = ();
                    type Output = http::Response<crate::contract::EmptyBody>;
                }
            };
        }
        op!(
            SafeParams,
            Safe,
            "/safe",
            "safe",
            EffectClass::ReadOnly,
            crate::contract::OriginPolicy::SAME_ORIGIN
        );
        op!(
            RestrictedParams,
            Restricted,
            "/restricted",
            "restricted",
            EffectClass::ReadOnly,
            crate::contract::OriginPolicy::new(&["https://app.example"])
        );
        op!(
            ConsequentialParams,
            Consequential,
            "/consequential",
            "consequential",
            EffectClass::Consequential,
            crate::contract::OriginPolicy::SAME_ORIGIN
        );

        let registry = RouteRegistry::build(vec![
            RouteEntry::from_spec::<Safe>().expect("safe"),
            RouteEntry::from_spec::<Restricted>().expect("restricted"),
            RouteEntry::from_spec::<Consequential>().expect("consequential"),
        ])
        .expect("registry");
        let files = compile(vec![SpecialFile::agents_json()], &registry, None).expect("compile");
        let text = String::from_utf8(files[0].1.bytes().to_vec()).expect("utf8");
        assert!(text.contains("\"operation\":\"safe\""));
        assert!(!text.contains("restricted"));
        assert!(!text.contains("consequential"));
        assert!(text.contains("\"requires_confirmation\":false"));
    }
}
