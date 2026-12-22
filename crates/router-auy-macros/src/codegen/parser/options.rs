//! Estruturas e enumeradores das opções aceitas pelas anotações.

use syn::{Expr, LitBool, LitInt, LitStr, Path, Type};

/// Lista de opções válidas de `#[route]`, usada em mensagens de erro.
pub(crate) const ROUTE_OPTIONS: &str = "handler = path, middleware = [path, ...], auth = public|authenticated, \
     effect = read_only|mutating|consequential, cache = private|no_store|public(seconds, \"version\"), \
     last_modified = seconds, handler_cache = bool, head_static = bool, content_type = \"type\", \
     vary = [\"header\", ...], cookie = session(\"name\"), cookies = [session(\"name\"), transient(\"name\", seconds)], form_method = ignore|put|put_patch|put_patch_delete, \
     preload = [\"path\", ...], indexable = bool, origins = [\"https://...\", ...], \
     cors_credentials = bool, cors_expose = [\"header\", ...], \
     cors_allow_headers = [\"header\", ...], csp = strict|same_origin|inline|CAMINHO, \
     csrf = exempt(\"motivo\")|capability(\"motivo\")|stateless(\"motivo\"), \
     referrer_policy = strict_origin_when_cross_origin|no_referrer|same_origin, \
     corp = same_origin|same_site|cross_origin, \
     budget = (bytes, events, concurrent), timeout = seconds, body = TYPE, query = TYPE, output = TYPE, \
     body_decoder = path";
/// Lista de opções válidas de `#[app]`, usada em mensagens de erro.
pub(crate) const APP_OPTIONS: &str = "middleware = [path, ...]";

#[derive(Clone, Copy)]
pub(crate) enum AuthOption {
    Public,
    Authenticated,
}

#[derive(Clone, Copy)]
pub(crate) enum EffectOption {
    ReadOnly,
    Mutating,
    Consequential,
}

pub(crate) enum CacheOption {
    Private,
    NoStore,
    Public(LitInt, LitStr),
}

#[derive(Clone, Copy)]
pub(crate) enum FormMethodOption {
    Ignore,
    Put,
    PutPatch,
    PutPatchDelete,
}

impl FormMethodOption {
    pub(crate) const fn ident(self) -> &'static str {
        match self {
            Self::Ignore => "IGNORE",
            Self::Put => "PUT",
            Self::PutPatch => "PUT_PATCH",
            Self::PutPatchDelete => "PUT_PATCH_DELETE",
        }
    }
}

pub(crate) enum CspOption {
    Strict,
    Static,
    Inline,
    Custom(Box<Expr>),
}

pub(crate) enum CookieOption {
    Session(LitStr),
    Transient(LitStr, u64),
}

pub(crate) enum CsrfOption {
    Exempt(LitStr),
    Capability(LitStr),
    Stateless(LitStr),
}

#[derive(Clone, Copy)]
pub(crate) enum ReferrerPolicyOption {
    StrictOriginWhenCrossOrigin,
    NoReferrer,
    SameOrigin,
}

impl ReferrerPolicyOption {
    pub(crate) const fn ident(self) -> &'static str {
        match self {
            Self::StrictOriginWhenCrossOrigin => "StrictOriginWhenCrossOrigin",
            Self::NoReferrer => "NoReferrer",
            Self::SameOrigin => "SameOrigin",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum CorpOption {
    SameOrigin,
    SameSite,
    CrossOrigin,
}

impl CorpOption {
    pub(crate) const fn ident(self) -> &'static str {
        match self {
            Self::SameOrigin => "SameOrigin",
            Self::SameSite => "SameSite",
            Self::CrossOrigin => "CrossOrigin",
        }
    }
}

pub(crate) struct BudgetOption {
    pub(crate) body_bytes: Expr,
    pub(crate) max_events: Expr,
    pub(crate) max_concurrent: Expr,
}

pub(crate) struct RouteArgs {
    pub(crate) method: String,
    pub(crate) path: LitStr,
    pub(crate) op: LitStr,
    pub(crate) handler: Path,
    pub(crate) middleware: Vec<Path>,
    pub(crate) auth: Option<AuthOption>,
    pub(crate) effect: Option<EffectOption>,
    pub(crate) cache: Option<CacheOption>,
    pub(crate) origins: Option<Vec<LitStr>>,
    pub(crate) budget: Option<BudgetOption>,
    pub(crate) timeout: Option<Expr>,
    pub(crate) body: Option<Type>,
    pub(crate) body_decoder: Option<Expr>,
    pub(crate) query: Option<Type>,
    pub(crate) output: Option<Type>,
    pub(crate) last_modified: Option<LitInt>,
    pub(crate) handler_cache: Option<LitBool>,
    pub(crate) head_static: Option<LitBool>,
    pub(crate) content_type: Option<LitStr>,
    pub(crate) vary: Option<Vec<LitStr>>,
    pub(crate) cookie: Option<LitStr>,
    pub(crate) cookies: Option<Vec<CookieOption>>,
    pub(crate) form_method: Option<FormMethodOption>,
    pub(crate) csp: Option<CspOption>,
    pub(crate) preload: Option<Vec<LitStr>>,
    pub(crate) indexable: Option<LitBool>,
    pub(crate) cors_credentials: Option<LitBool>,
    pub(crate) cors_expose: Option<Vec<LitStr>>,
    pub(crate) cors_allow_headers: Option<Vec<LitStr>>,
    pub(crate) csrf: Option<CsrfOption>,
    pub(crate) referrer_policy: Option<ReferrerPolicyOption>,
    pub(crate) corp: Option<CorpOption>,
}
pub(crate) struct NoArgs;

pub(crate) struct AppArgs {
    pub(crate) middleware: Vec<Path>,
}

pub(crate) struct ScopeArgs {
    pub(crate) state: Expr,
    pub(crate) routes: Vec<Type>,
    pub(crate) with: Vec<Expr>,
}
