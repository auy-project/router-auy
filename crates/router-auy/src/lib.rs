#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! Roteamento seguro e tipado: o adaptador verificável do contrato AIOA.
//!
//! O contrato é neutro em relação ao adaptador HTTP. A projeção `axum` vive atrás da feature
//! `axum-adapter`; o núcleo só conhece `http`, `http-body`, `bytes` e `serde`.
//!
//! A invariante central é: contrato nomeia a operação, adaptador valida, destino autoriza por
//! requisição. Nenhum texto de request escolhe verbo, destino ou permissão.

// O parser de query vive no adaptador; sem a feature o lint de dependências
// não enxerga o uso e precisa desta referência explícita.
#[cfg(not(feature = "axum-adapter"))]
use form_urlencoded as _;
#[cfg(not(feature = "axum-adapter"))]
use router_auy_macros as _;

pub mod asset;
pub mod authority;
pub mod contract;
pub mod error;
pub mod link;
pub mod policy;
pub mod projection;
pub mod redirect;
pub mod registry;
pub mod special;
pub mod teapot;
pub mod untrusted;

#[cfg(feature = "axum-adapter")]
pub mod adapter;
#[cfg(feature = "axum-adapter")]
mod form_method;
#[cfg(all(feature = "axum-adapter", feature = "multipart"))]
pub mod multipart;
#[cfg(feature = "axum-adapter")]
pub mod response;

extern crate self as router_auy;

#[cfg(feature = "axum-adapter")]
pub use router_auy_macros::{app, middleware, route, scope};

/// Superfície recomendada: anotações, contrato e adaptador num só import.
///
/// `use router_auy::prelude::*;` basta para declarar e montar uma aplicação v2.
/// Os reexports de [`crate::__private`] são apenas para expansão de macros.
#[cfg(feature = "axum-adapter")]
pub mod prelude {
    pub use crate::adapter::{App, Body, BodyStream, Ctx, Request, Response, RouteResult, Routes};
    pub use crate::contract::{BodyDecoder, BodyFuture, RequestBody};
    pub use crate::error::{ErrorEnvelope, RouteError};
    pub use crate::response;
    pub use bytes::Bytes;
    pub use http::request::Parts;
    pub use http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
    pub use router_auy_macros::{app, middleware, route, scope};
    pub use serde::Deserialize;
}

/// Reexports estáveis para expansão de macros. Não é superfície de uso.
#[cfg(feature = "axum-adapter")]
#[doc(hidden)]
pub mod __private {
    pub use crate::adapter::{
        Ctx, ErasedMiddleware, RouteMeta, RouteResult, Routes, TypedRoute, route_meta_conflict,
        route_op_conflict,
    };
    pub use crate::error::RouteError;
    pub use axum;
    pub use http;
    pub use serde;
}

/// Derive `Deserialize` no caminho curto: evita `__private` no exemplo mínimo.
#[cfg(feature = "axum-adapter")]
pub use serde::Deserialize;
