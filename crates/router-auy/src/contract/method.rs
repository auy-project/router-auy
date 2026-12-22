//! Semântica de método, efeito, orçamento, origem e CSRF.

use http::Method;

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
    credentials: bool,
    readable: &'static [&'static str],
    allowed_headers: &'static [&'static str],
}

impl OriginPolicy {
    /// Same-origin apenas.
    pub const SAME_ORIGIN: Self = Self {
        allowed: &[],
        exposed: &[],
        credentials: false,
        readable: &[],
        allowed_headers: &[],
    };

    /// Origens permitidas.
    #[must_use]
    pub const fn new(allowed: &'static [&'static str]) -> Self {
        Self {
            allowed,
            exposed: &[],
            credentials: false,
            readable: &[],
            allowed_headers: &[],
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
    /// Permite credenciais na resposta CORS.
    ///
    /// `Access-Control-Allow-Credentials` só é emitido quando a origem da
    /// requisição está na allowlist; a política de sessão continua separada.
    #[must_use]
    pub const fn with_credentials(mut self) -> Self {
        self.credentials = true;
        self
    }

    /// Headers que o cliente pode ler na resposta CORS.
    ///
    /// Não confundir com `with_exposed`: ali a lista controla
    /// `frame-ancestors`, aqui controla `Access-Control-Expose-Headers`.
    #[must_use]
    pub const fn with_readable_headers(mut self, headers: &'static [&'static str]) -> Self {
        self.readable = headers;
        self
    }

    /// Se a operação permite credenciais CORS.
    #[must_use]
    pub const fn credentials(self) -> bool {
        self.credentials
    }

    /// Headers legíveis por JavaScript na resposta CORS.
    #[must_use]
    pub const fn readable(self) -> &'static [&'static str] {
        self.readable
    }

    /// Headers de requisição aceitos no preflight CORS.
    #[must_use]
    pub const fn with_allowed_headers(mut self, headers: &'static [&'static str]) -> Self {
        self.allowed_headers = headers;
        self
    }

    /// Allowlist de `Access-Control-Request-Headers`.
    #[must_use]
    pub const fn allowed_headers(self) -> &'static [&'static str] {
        self.allowed_headers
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

/// Isenção de CSRF declarada pela operação.
///
/// A isenção é uma exceção nomeada: só vale com um motivo escrito e uma
/// allowlist de origem explícita, nunca com cookie de sessão.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CsrfRoute {
    /// Valida CSRF quando a requisição mutante carrega sessão.
    Inherit,
    /// Isenta a operação, registrando o motivo no manifesto.
    Exempt(&'static str),
    /// Rota de capability: bearer no path, sem sessão, com origem declarada.
    Capability(&'static str),
    /// Rota pública sem sessão nem cookie de autoridade ambiente (ex.: ticket anônimo).
    Stateless(&'static str),
}

impl CsrfRoute {
    /// Motivo declarado, quando isento, capability ou stateless.
    #[must_use]
    pub const fn reason(self) -> Option<&'static str> {
        match self {
            Self::Inherit => None,
            Self::Exempt(reason) | Self::Capability(reason) | Self::Stateless(reason) => {
                Some(reason)
            }
        }
    }

    /// Se a operação isenta CSRF.
    #[must_use]
    pub const fn is_exempt(self) -> bool {
        matches!(self, Self::Exempt(_))
    }

    /// Se a operação é uma rota de capability.
    #[must_use]
    pub const fn is_capability(self) -> bool {
        matches!(self, Self::Capability(_))
    }

    /// Se a operação é pública sem sessão/cookie de autoridade ambiente.
    #[must_use]
    pub const fn is_stateless(self) -> bool {
        matches!(self, Self::Stateless(_))
    }

    /// Se a operação dispensa a validação de CSRF.
    #[must_use]
    pub const fn skips_csrf(self) -> bool {
        self.is_exempt() || self.is_capability() || self.is_stateless()
    }
}
