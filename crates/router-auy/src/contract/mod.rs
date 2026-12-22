//! Contrato neutro: tipos que o consumidor declara e o adaptador projeta.
//!
//! Nada aqui conhece `axum`. `PathParams` e `Project` são implementados para tipos do
//! adaptador atrás da feature `axum-adapter`.
//!
//! Uma ideia, um lugar: parâmetros em `params`, semântica de método em `method`,
//! cache e cookie em `cache`, validadores em `etag`, CSP em `csp` e a
//! especificação da operação em `spec`.

pub(crate) mod body;
pub(crate) mod cache;
pub(crate) mod csp;
pub(crate) mod etag;
pub(crate) mod method;
pub(crate) mod params;
pub(crate) mod security;
pub(crate) mod spec;

/// Aliás do contrato canônico de cache: a classe é a mesma, sem segundo enum.
pub use commons_auy::cache::CacheClass as Visibility;

pub(crate) const LONG_CACHE_THRESHOLD_SECS: u64 = 86_400;

pub use body::{BodyDecoder, BodyFuture, RequestBody, media_type};
pub use cache::{CachePlan, CookiePolicy, SameSite};
pub use csp::Csp;
pub use etag::{Conditional, ETag};
pub use method::{
    AuthRequirement, Budget, CsrfRoute, EffectClass, FormMethod, MethodProperties, OriginPolicy,
};
pub use params::{BytesBody, EmptyBody, OperationId, PathParams, Project};
pub use security::{CrossOriginResourcePolicy, ReferrerPolicy};
pub use spec::RouteSpec;
#[doc(hidden)]
pub use spec::sealed;
