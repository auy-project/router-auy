//! Link interno: a mesma testemunha do match, sem segundo compilador de path.

use http::Uri;

use crate::contract::{PathParams, RouteSpec};

/// URI reversa da operação.
///
/// Percent-encoding vem do `TypedPath`; nenhuma interpolação manual é aceita.
#[must_use]
pub fn link<R: RouteSpec>(params: &R::Params) -> Uri {
    params.to_uri()
}
