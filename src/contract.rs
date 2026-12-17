//! Contrato neutro: tipos que o consumidor declara e o adaptador projeta.
//!
//! Nada aqui conhece `axum`. `PathParams` e `Project` são implementados para tipos do
//! adaptador atrás da feature `axum-adapter`.

use std::fmt;
use std::time::Duration;

use bytes::Bytes;
use http::{HeaderValue, Method, Uri};
use http_body::Body;
use serde::de::DeserializeOwned;

use crate::error::RouteError;

/// Selo convencional do contrato.
///
/// É público para que o derive do consumidor possa implementá-lo; não é uma
/// superfície para uso direto.
#[doc(hidden)]
pub mod sealed {
    /// Marca um tipo como parte do contrato.
    pub trait Sealed {}
}

/// Identidade estável de uma operação.
///
/// O formato é o mesmo aceito por `WebMCP`: 1–128 caracteres ASCII de
/// `[A-Za-z0-9_.-]`. `from_static` não valida; `try_new` e `finish` validam.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OperationId(&'static str);

impl OperationId {
    /// Constrói sem validar. Use só em contexto de contrato; `finish` valida o registry.
    #[must_use]
    pub const fn from_static(value: &'static str) -> Self {
        Self(value)
    }

    /// Constrói validando o formato.
    pub fn try_new(value: &'static str) -> Result<Self, RouteError> {
        Self(value).validate()
    }

    /// Valida o formato.
    pub fn validate(self) -> Result<Self, RouteError> {
        if self.0.is_empty() || self.0.len() > 128 {
            return Err(RouteError::InvalidRequest {
                reason: "operation id deve ter 1–128 caracteres",
            });
        }
        if !self
            .0
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
        {
            return Err(RouteError::InvalidRequest {
                reason: "operation id aceita apenas [A-Za-z0-9_.-]",
            });
        }
        Ok(self)
    }

    /// Texto da operação.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for OperationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl fmt::Debug for OperationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "OperationId({:?})", self.0)
    }
}

/// Parâmetros de path tipados.
///
/// Implementado pelo consumidor via `TypedPath`; o adaptador fornece a implementação
/// blanket para `axum_extra::routing::TypedPath`.
pub trait PathParams: DeserializeOwned {
    /// O path com capturas, por exemplo `/orders/{id}`.
    const PATH: &'static str;

    /// URI reversa percent-encoded.
    fn to_uri(&self) -> Uri;
}

/// Projeção de uma saída de caso de uso em resposta HTTP.
pub trait Project {
    /// Corpo produzido.
    type Body: Body<Data = Bytes> + Send + 'static;

    /// Converte em resposta `http`.
    fn project(self) -> http::Response<Self::Body>;
}

impl<B> Project for http::Response<B>
where
    B: Body<Data = Bytes> + Send + 'static,
{
    type Body = B;

    fn project(self) -> Self {
        self
    }
}

/// Requisito de autenticação. Não é concessão de permissão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AuthRequirement {
    /// Sem sessão exigida.
    Public,
    /// Sessão e decisão de `auth-auy` exigidas.
    Authenticated,
}

/// Classe de efeito de uma operação.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EffectClass {
    /// Leitura sem efeito.
    ReadOnly,
    /// Escrita reversível.
    Mutating,
    /// Publicar, cobrar, enviar, apagar, alterar permissão ou deploy.
    Consequential,
}

impl EffectClass {
    /// Se exige `dry-run`, diff e confirmação humana.
    #[must_use]
    pub const fn requires_confirmation(self) -> bool {
        matches!(self, Self::Consequential)
    }
}

/// Orçamento declarado por operação.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Tamanho máximo do corpo da requisição.
    pub body_bytes: usize,
    /// Tempo máximo da operação.
    pub duration: Duration,
    /// Eventos máximos em stream.
    pub max_events: u32,
    /// Concorrência máxima.
    pub max_concurrent: usize,
}

impl Budget {
    /// Default pequeno e seguro.
    pub const DEFAULT: Self = Self {
        body_bytes: 1_048_576,
        duration: Duration::from_secs(30),
        max_events: 1_024,
        max_concurrent: 64,
    };
}

/// Política de origem de uma operação.
///
/// Lista vazia significa same-origin: nenhuma origem cross-origin é aceita.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OriginPolicy {
    allowed: &'static [&'static str],
    exposed: &'static [&'static str],
}

impl OriginPolicy {
    /// Same-origin apenas.
    pub const SAME_ORIGIN: Self = Self {
        allowed: &[],
        exposed: &[],
    };

    /// Origens permitidas.
    #[must_use]
    pub const fn new(allowed: &'static [&'static str]) -> Self {
        Self {
            allowed,
            exposed: &[],
        }
    }

    /// Origens que podem chamar a operação.
    #[must_use]
    pub const fn allowed(self) -> &'static [&'static str] {
        self.allowed
    }

    /// Origens que podem embutir a página `WebMCP`.
    #[must_use]
    pub const fn exposed(self) -> &'static [&'static str] {
        self.exposed
    }

    /// Declara as origens que podem embutir a página.
    #[must_use]
    pub const fn with_exposed(mut self, exposed: &'static [&'static str]) -> Self {
        self.exposed = exposed;
        self
    }

    /// Se a origem pode chamar.
    #[must_use]
    pub fn allows(self, origin: &str) -> bool {
        self.allowed.contains(&origin)
    }

    /// Se a origem pode embutir.
    #[must_use]
    pub fn exposes(self, origin: &str) -> bool {
        self.exposed.contains(&origin)
    }
}

/// Visibilidade de cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Visibility {
    /// Compartilhável.
    Public,
    /// Só do cliente.
    Private,
    /// Não armazenar.
    NoStore,
}

/// Plano de cache declarado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CachePlan {
    /// Visibilidade.
    pub visibility: Visibility,
    /// `max-age`.
    pub max_age: Option<Duration>,
    /// `s-maxage`.
    pub s_maxage: Option<Duration>,
    /// `immutable` só com URL hasheada.
    pub immutable: bool,
    /// Versão da representação para ETag fraco.
    pub version: &'static str,
    /// Último modificado em segundos desde a época, quando declarado.
    pub last_modified: Option<u64>,
}

impl CachePlan {
    /// Resposta privada sem prazo.
    pub const PRIVATE: Self = Self {
        visibility: Visibility::Private,
        max_age: None,
        s_maxage: None,
        immutable: false,
        version: "1",
        last_modified: None,
    };

    /// Resposta que não pode ser armazenada.
    pub const NO_STORE: Self = Self {
        visibility: Visibility::NoStore,
        max_age: None,
        s_maxage: None,
        immutable: false,
        version: "1",
        last_modified: None,
    };

    /// Asset imutável.
    pub const ASSET: Self = Self {
        visibility: Visibility::Public,
        max_age: Some(Duration::from_hours(8_760)),
        s_maxage: Some(Duration::from_hours(8_760)),
        immutable: true,
        version: "asset",
        last_modified: None,
    };

    /// Público com prazo.
    #[must_use]
    pub const fn public(max_age: Duration, version: &'static str) -> Self {
        Self {
            visibility: Visibility::Public,
            max_age: Some(max_age),
            s_maxage: None,
            immutable: false,
            version,
            last_modified: None,
        }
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

/// Política de cookie de sessão.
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
}

impl CookiePolicy {
    /// Sem cookie.
    pub const NONE: Self = Self {
        name: "",
        path: "/",
        same_site: SameSite::Lax,
        secure: true,
        http_only: true,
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
        }
    }

    /// Se não há cookie declarado.
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.name.is_empty()
    }
}

/// ETag forte ou fraca.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ETag {
    weak: bool,
    value: Box<str>,
}

impl ETag {
    /// ETag forte.
    pub fn strong(value: impl Into<Box<str>>) -> Result<Self, RouteError> {
        Self::new(false, value.into())
    }

    /// ETag fraca.
    pub fn weak(value: impl Into<Box<str>>) -> Result<Self, RouteError> {
        Self::new(true, value.into())
    }

    fn new(weak: bool, value: Box<str>) -> Result<Self, RouteError> {
        if value.is_empty()
            || !value
                .bytes()
                .all(|byte| byte == 0x21 || (0x23..=0x7e).contains(&byte))
        {
            return Err(RouteError::InvalidRequest {
                reason: "etag opaque-tag inválida",
            });
        }
        Ok(Self { weak, value })
    }

    /// Se é fraca.
    #[must_use]
    pub const fn is_weak(&self) -> bool {
        self.weak
    }

    /// Valor sem quotes.
    #[must_use]
    pub fn opaque(&self) -> &str {
        &self.value
    }

    /// Valor pronto para o header.
    pub fn to_header_value(&self) -> Result<HeaderValue, RouteError> {
        HeaderValue::from_str(&self.to_string()).map_err(|_| RouteError::InvalidRequest {
            reason: "etag não é header válido",
        })
    }
}

impl fmt::Display for ETag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let prefix = if self.weak { "W/" } else { "" };
        write!(formatter, "{prefix}\"{}\"", self.value)
    }
}

/// Resultado da avaliação condicional, antes do caso de uso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conditional {
    /// Segue para o caso de uso.
    Proceed,
    /// `304`: responder só com metadados.
    NotModified,
    /// `412`: pré-condição falhou.
    PreconditionFailed,
}

/// Especificação de uma operação.
///
/// É implementada pelo consumidor. `Params` carrega o path; não há `const PATH` duplicado.
pub trait RouteSpec: sealed::Sealed + Sized {
    /// Identidade fechada.
    const OP: OperationId;
    /// Método HTTP.
    const METHOD: Method;
    /// Requisito de autenticação.
    const AUTH: AuthRequirement;
    /// Classe de efeito.
    const EFFECT: EffectClass;
    /// Plano de cache.
    const CACHE: CachePlan = CachePlan::PRIVATE;
    /// Política de origem.
    const ORIGINS: OriginPolicy = OriginPolicy::SAME_ORIGIN;
    /// Orçamento.
    const BUDGET: Budget = Budget::DEFAULT;
    /// Headers que variam a resposta.
    const VARY: &'static [&'static str] = &[];
    /// Cookie de sessão.
    const COOKIE: CookiePolicy = CookiePolicy::NONE;
    /// Tipo de conteúdo da resposta.
    const CONTENT_TYPE: &'static str = "application/json";
    /// Tamanho declarado da representação, quando conhecido.
    const CONTENT_LENGTH: Option<u64> = None;
    /// Se o handler é dono de `ETag`, `Cache-Control`, `Content-Type` e `Content-Length`.
    ///
    /// Use quando a identidade da representação vem de um manifesto (asset) e não da rota.
    const HANDLER_CACHE: bool = false;

    /// Parâmetros tipados.
    type Params: PathParams;
    /// Corpo aceito.
    type Body: DeserializeOwned;
    /// Saída projetável.
    type Output: Project;
}
