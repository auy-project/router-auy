#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! Roteamento seguro e tipado: o adaptador verificável do contrato AIOA.
//!
//! O contrato é neutro em relação ao adaptador HTTP. A projeção `axum` vive atrás da feature
//! `axum-adapter`; o núcleo só conhece `http`, `http-body`, `bytes` e `serde`.
//!
//! A invariante central é: contrato nomeia a operação, adaptador valida, destino autoriza por
//! requisição. Nenhum texto de request escolhe verbo, destino ou permissão.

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
