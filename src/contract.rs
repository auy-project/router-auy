//! Contrato neutro: tipos que o consumidor declara e o adaptador projeta.
//!
//! Nada aqui conhece `axum`. `PathParams` e `Project` são implementados para tipos do
//! adaptador atrás da feature `axum-adapter`.

use std::convert::Infallible;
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

    /// Nome de teste convencional derivado do id: `op_` seguido do id com
    /// caracteres não alfanuméricos trocados por `_`.
    ///
    /// O registry recusa dois ids com o mesmo nome de teste, para que a
    /// convenção não colida.
    #[must_use]
    pub fn test_name(self) -> String {
        let mut name = String::with_capacity(self.0.len().saturating_add(3));
        name.push_str("op_");
        for byte in self.0.bytes() {
            name.push(if byte.is_ascii_alphanumeric() {
                char::from(byte)
            } else {
                '_'
            });
        }
        name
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
#[diagnostic::on_unimplemented(
    message = "`{Self}` não é um path tipado",
    label = "o router recusa `Path<String>`/`HashMap` como parâmetros",
    note = "use um newtype que implemente `FromStr`, como em `#[derive(axum_extra::routing::TypedPath)]`"
)]
pub trait PathParams: DeserializeOwned {
    /// O path com capturas, por exemplo `/orders/{id}`.
    const PATH: &'static str;

    /// URI reversa percent-encoded.
    fn to_uri(&self) -> Uri;
}

/// Corpo vazio: a resposta sem representação (`304`, `303`, `418` textual não).
///
/// `http-body` não traz `Empty`; este tipo cobre a necessidade sem dependência nova.
#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyBody;

impl Body for EmptyBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(None)
    }

    fn is_end_stream(&self) -> bool {
        true
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(0)
    }
}

/// Corpo com uma única carga de bytes.
///
/// Cobre respostas de corpo estático pequeno (`418`, redirect com mensagem) sem
/// depender de `http-body-util`, que não é dependência do crate.
#[derive(Clone, Debug)]
pub struct BytesBody(Option<Bytes>);

impl BytesBody {
    /// Corpo com a carga declarada.
    #[must_use]
    pub const fn new(bytes: Bytes) -> Self {
        Self(Some(bytes))
    }
}

impl Body for BytesBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(self.0.take().map(|bytes| Ok(http_body::Frame::data(bytes))))
    }

    fn is_end_stream(&self) -> bool {
        self.0.is_none()
    }

    fn size_hint(&self) -> http_body::SizeHint {
        http_body::SizeHint::with_exact(
            self.0
                .as_ref()
                .map_or(0, |bytes| u64::try_from(bytes.len()).unwrap_or(u64::MAX)),
        )
    }
}

/// Projeção de uma saída de caso de uso em resposta HTTP.
#[diagnostic::on_unimplemented(
    message = "`{Self}` não é uma saída projetável",
    label = "a saída precisa implementar `Project`",
    note = "devolva `http::Response<B>` ou implemente `Project` para o seu tipo"
)]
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

/// Propriedades semânticas de um método HTTP (RFC 9110 §9.2.1).
///
/// Fonte única: validação de spec, `Guard` de origem/CSRF e `Allow` consultam
/// este tipo em vez de repetir `matches!`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodProperties {
    /// Método não muda estado (`GET`, `HEAD`, `OPTIONS`, `TRACE`).
    pub safe: bool,
    /// Repetir a requisição idêntica tem o mesmo efeito (`PUT`, `DELETE` e os seguros).
    pub idempotent: bool,
    /// Resposta pode ser armazenada por cache sem freshness explícita.
    pub cacheable: bool,
}

impl MethodProperties {
    /// Propriedades do método.
    ///
    /// `POST` só é cacheável com freshness explícita, por isso não é aqui;
    /// método desconhecido é tratado como inseguro.
    #[must_use]
    pub fn of(method: &Method) -> Self {
        match method.as_str() {
            "GET" | "HEAD" => Self {
                safe: true,
                idempotent: true,
                cacheable: true,
            },
            "OPTIONS" | "TRACE" => Self {
                safe: true,
                idempotent: true,
                cacheable: false,
            },
            "PUT" | "DELETE" => Self {
                safe: false,
                idempotent: true,
                cacheable: false,
            },
            _ => Self {
                safe: false,
                idempotent: false,
                cacheable: false,
            },
        }
    }
}

/// Métodos aceitos via campo `_method` de formulário.
///
/// O override nunca muda o roteamento: a rota é registrada pelo método de fio
/// (`POST`). Ele troca o método semântico antes de origem/CSRF, e só para os
/// métodos declarados; `GET`, `HEAD` e `OPTIONS` nunca são alcançáveis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormMethod {
    put: bool,
    patch: bool,
    delete: bool,
}

impl FormMethod {
    /// Ignora o campo `_method` (default).
    pub const IGNORE: Self = Self {
        put: false,
        patch: false,
        delete: false,
    };
    /// Aceita `_method=put`.
    pub const PUT: Self = Self {
        put: true,
        patch: false,
        delete: false,
    };
    /// Aceita `_method=put` e `_method=patch`.
    pub const PUT_PATCH: Self = Self {
        put: true,
        patch: true,
        delete: false,
    };
    /// Aceita `_method=put`, `_method=patch` e `_method=delete`.
    pub const PUT_PATCH_DELETE: Self = Self {
        put: true,
        patch: true,
        delete: true,
    };

    /// Se o campo `_method` é ignorado.
    #[must_use]
    pub const fn is_ignore(self) -> bool {
        !self.put && !self.patch && !self.delete
    }

    /// Se o método é aceito pelo override.
    #[must_use]
    pub fn allows(self, method: &Method) -> bool {
        match method.as_str() {
            "PUT" => self.put,
            "PATCH" => self.patch,
            "DELETE" => self.delete,
            _ => false,
        }
    }

    /// Converte o token de `_method` no método, se declarado e aceito.
    #[must_use]
    pub fn parse(self, token: &str) -> Option<Method> {
        let method = match token.to_ascii_lowercase().as_str() {
            "put" => Method::PUT,
            "patch" => Method::PATCH,
            "delete" => Method::DELETE,
            _ => return None,
        };
        self.allows(&method).then_some(method)
    }
}

/// Orçamento declarado por operação.
///
/// O tempo não mora aqui: prazo é `RouteSpec::TIMEOUT` e só existe quando a
/// operação declara um. Aplicar `timeout` a toda requisição custa um registro de
/// timer por chamada e não cobre o streaming do corpo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Tamanho máximo do corpo da requisição.
    pub body_bytes: usize,
    /// Eventos máximos em stream.
    pub max_events: u32,
    /// Concorrência máxima.
    pub max_concurrent: usize,
}

impl Budget {
    /// Default pequeno e seguro.
    pub const DEFAULT: Self = Self {
        body_bytes: 1_048_576,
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

/// Isenção de CSRF declarada pela operação.
///
/// A isenção é uma exceção nomeada: só vale com um motivo escrito e uma
/// allowlist de origem explícita, nunca com cookie de sessão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsrfRoute {
    /// Valida CSRF quando a requisição mutante carrega sessão.
    Inherit,
    /// Isenta a operação, registrando o motivo no manifesto.
    Exempt(&'static str),
}

impl CsrfRoute {
    /// Motivo declarado, quando isento.
    #[must_use]
    pub const fn reason(self) -> Option<&'static str> {
        match self {
            Self::Inherit => None,
            Self::Exempt(reason) => Some(reason),
        }
    }

    /// Se a operação isenta CSRF.
    #[must_use]
    pub const fn is_exempt(self) -> bool {
        matches!(self, Self::Exempt(_))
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

/// Política de `Content-Security-Policy` declarada por operação.
///
/// O adaptador deriva o header; o handler não escolhe valor. `frame-ancestors`
/// não pertence a esta lista: vem de [`OriginPolicy::exposed`], para que uma
/// única fonte responda quem pode embutir a página.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Csp {
    directives: &'static [(&'static str, &'static [&'static str])],
}

impl Csp {
    /// Marcador substituído pelo nonce da requisição.
    pub const NONCE: &'static str = "{nonce}";

    /// Política fechada para HTML servido por este adaptador.
    ///
    /// Cobre script com nonce e `strict-dynamic`, estilo próprio com nonce,
    /// imagem própria e `data:`, fonte própria e `connect-src 'self'`; o resto
    /// herda `default-src 'none'`. É o mínimo que deixa `html-auy` +
    /// `css-auy` + `template-auy` funcionarem sem abrir a política a esmo.
    pub const STRICT: Self = Self {
        directives: &[
            ("default-src", &["'none'"]),
            (
                "script-src",
                &["'self'", "'nonce-{nonce}'", "'strict-dynamic'"],
            ),
            ("style-src", &["'self'", "'nonce-{nonce}'"]),
            ("img-src", &["'self'", "data:"]),
            ("font-src", &["'self'"]),
            ("connect-src", &["'self'"]),
            ("object-src", &["'none'"]),
            ("base-uri", &["'none'"]),
            ("form-action", &["'self'"]),
        ],
    };

    /// Política declarada pelo consumidor.
    #[must_use]
    pub const fn new(directives: &'static [(&'static str, &'static [&'static str])]) -> Self {
        Self { directives }
    }

    /// Diretivas declaradas, na ordem canônica de emissão.
    #[must_use]
    pub const fn directives(self) -> &'static [(&'static str, &'static [&'static str])] {
        self.directives
    }

    /// Serializa o header com o nonce e as origens que podem embutir.
    ///
    /// Fonte já validada no boot; o nonce é validado pelo adaptador. Fonte com
    /// `{nonce}` é omitida quando não há nonce. Diretiva sem fonte emitida vira
    /// `'none'`, como no resto do stack.
    #[must_use]
    pub fn header(self, nonce: Option<&str>, ancestors: &str) -> String {
        let mut out = String::with_capacity(256);
        for (index, (name, sources)) in self.directives.iter().enumerate() {
            if index > 0 {
                out.push_str("; ");
            }
            out.push_str(name);
            let mut emitted = false;
            for source in *sources {
                let pushed = push_csp_source(&mut out, source, nonce);
                emitted |= pushed;
            }
            if !emitted {
                out.push_str(" 'none'");
            }
        }
        out.push_str("; frame-ancestors ");
        out.push_str(ancestors);
        out
    }
}

/// Acrescenta uma fonte à diretiva; devolve se algo foi emitido.
fn push_csp_source(out: &mut String, source: &str, nonce: Option<&str>) -> bool {
    if let Some((before, after)) = source.split_once(Csp::NONCE) {
        let Some(nonce) = nonce else {
            return false;
        };
        out.push(' ');
        out.push_str(before);
        out.push_str(nonce);
        out.push_str(after);
        return true;
    }
    out.push(' ');
    out.push_str(source);
    true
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
    /// Prazo máximo do handler, quando declarado.
    ///
    /// `None` (default) não registra timer: o custo por requisição é pago por
    /// todas as rotas quando o timeout é sempre ligado.
    const TIMEOUT: Option<Duration> = None;
    /// Se `HEAD` pode ser respondido sem executar o handler.
    ///
    /// `false` (default) executa e descarta o corpo, para que status, `ETag` e
    /// `Content-Length` sejam idênticos aos de `GET`. `true` só para assets
    /// estáticos cujo status não depende do caso de uso.
    const HEAD_STATIC: bool = false;
    /// Política de CSP derivada no adaptador.
    const CSP: Csp = Csp::STRICT;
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
    /// Isenção de CSRF declarada pela operação.
    ///
    /// O default valida CSRF em toda mutação com sessão. `Exempt` exige motivo
    /// não vazio e allowlist de origem; ver [`CsrfRoute`].
    const CSRF: CsrfRoute = CsrfRoute::Inherit;

    /// Métodos aceitos via campo `_method` de formulário.
    ///
    /// O default ignora o campo. Quando declarado, o adaptador lê o corpo do
    /// formulário antes das checagens e troca o método semântico; a rota
    /// continua registrada pelo método de fio.
    const FORM_METHOD: FormMethod = FormMethod::IGNORE;
    /// Recursos públicos e estáticos a pré-carregar com `Link: rel=preload`.
    ///
    /// Cada path precisa resolver para asset servido pelo app; URL de sessão é
    /// recusada no boot.
    const PRELOAD: &'static [&'static str] = &[];
    /// Caminho interno do JSON de Speculation Rules.
    ///
    /// Só é aceito em operação pública: regra em página autenticada pré-renderiza
    /// conteúdo de sessão.
    const SPECULATION_RULES: Option<&'static str> = None;
    /// Se a operação pode aparecer em `sitemap.xml`.
    ///
    /// O default é não indexável: entrar no sitemap é declaração explícita. Com
    /// captura no path a operação nunca entra (não há URL única a enumerar).
    const INDEXABLE: bool = false;

    /// Parâmetros tipados.
    type Params: PathParams;
    /// Corpo aceito.
    type Body: DeserializeOwned;
    /// Saída projetável.
    type Output: Project;
}
