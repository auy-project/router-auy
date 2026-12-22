//! Adaptador `axum`: monta a operação, fecha o registry e aplica a política por requisição.
//!
//! O adaptador não concede autorização. Ele valida origem, CSRF, IP e orçamento, chama a
//! porta de autorização e projeta a resposta. Nenhuma camada global decide acesso.

use commons_auy::{auy_trace, auy_trace_result};
use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::str::FromStr;
use std::sync::{Arc, LazyLock};
use std::task::{Context, Poll};
use tower::Service;

use axum::Router;
use axum::extract::{
    ConnectInfo, DefaultBodyLimit, Form, FromRequest, FromRequestParts, Json, OriginalUri, Query,
    State,
};
use axum::handler::Handler;
use axum::response::IntoResponse;
use axum::routing::{MethodFilter, get, on};
use http::request::Parts;
use http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, header, uri::Authority};
use http_body::{Body as _, Frame, SizeHint};
use serde::de::DeserializeOwned;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::asset::{
    AssetKey, AssetSource, REPR_DIGEST, decode_path, etag_matches, revalidated_response,
    versioned_cache,
};
use crate::authority::{
    AuthContext, AuthMechanism, Authorizer, ConfirmationLedger, CsrfConfig, EffectDecision,
    EffectRequest, Grant, IpPolicySet, NonceSource, RateKey, RateLimitPolicy, RateLimiter,
    TrustedProxies, client_ip,
};
use crate::contract::{
    AuthRequirement, Conditional, ETag, MethodProperties, OperationId, OriginPolicy, PathParams,
    RequestBody, RouteSpec,
};
use crate::error::RouteError;
use crate::policy::{
    RangeDecision, SecurityValues, evaluate_conditional, evaluate_range, origin_allowed,
    unsatisfiable_content_range,
};
use crate::registry::{RouteEntry, RouteRegistry};

/// Corpo HTTP usado pelo adaptador.
pub type Body = axum::body::Body;

/// Requisição entregue ao middleware.
pub type Request<T = Body> = http::Request<T>;

/// Resposta devolvida por um handler.
pub type Response<T = Body> = http::Response<T>;

pub(crate) mod app;
pub(crate) mod asset;
pub(crate) mod body;
pub(crate) mod canonical;
pub(crate) mod context;
pub(crate) mod response;
pub(crate) mod route;
pub(crate) mod routes;
pub(crate) mod routes_build;
pub(crate) mod routes_execute;
pub(crate) mod security;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

pub use self::app::App;
pub use self::context::{
    BodyStream, ClientIp, CspNonce, Ctx, ErasedMiddleware, RouteMeta, RouteResult, TypedRoute,
    route_meta_conflict, route_op_conflict,
};
pub use self::routes::Routes;
pub use self::security::SERVICE_WORKER_PATH;

pub(crate) use self::asset::serve_asset;
pub(crate) use self::body::PermitBody;
pub(crate) use self::canonical::{CanonicalOrigin, canonical_redirect};
pub(crate) use self::context::extraction_error;
pub(crate) use self::response::{
    apply_middleware, apply_response_headers, bound_response, cors_headers, decode_declared,
    execute, pre_conditional, response_nonce, validate_response_headers, vary_for_policy,
};
pub(crate) use self::route::{CanonicalOriginSlot, RequestGate, RoutePorts, RouteRuntime};
pub(crate) use self::security::{
    WORKER_CACHE, allow_value, append_vary, cors_method_allowed, is_document, preflight,
    preload_as, serve_revalidated, with_applied_security, with_canonical_security,
};
