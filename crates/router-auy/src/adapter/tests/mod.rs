#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::Body;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use http::{StatusCode, Uri};
use serde::Deserialize;
use tower::ServiceExt as _;

use crate::adapter::*;
use crate::authority::IpPolicy;
use crate::contract::{EffectClass, PathParams, RouteSpec, sealed::Sealed};

pub use self::support::*;

mod body_extensions;
mod support;

mod auth_gate;
mod auth_integration;
mod group_01;
mod group_02;
mod group_03;
mod group_04;
mod group_05;
mod group_06;
mod security_extensions;
