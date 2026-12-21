#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::adapter::*;
use crate::contract::{
    Budget, CachePlan, CookiePolicy, EffectClass, OriginPolicy, PathParams, RouteSpec,
    sealed::Sealed,
};
use axum::body::Body;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use http::{StatusCode, Uri};
use serde::Deserialize;
use tower::ServiceExt as _;

mod helpers_a;
mod helpers_b;

pub use self::helpers_a::*;
pub use self::helpers_b::*;
