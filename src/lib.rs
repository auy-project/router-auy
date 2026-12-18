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

/// Reexports estáveis para expansão de macros. Não é superfície de uso.
#[cfg(feature = "axum-adapter")]
#[doc(hidden)]
pub mod __private {
    pub use axum;
    pub use http;
    pub use serde;
}

/// Declara parâmetros de path estáticos: struct unitário, `FromRequestParts`,
/// `PathParams` e `Sealed`.
///
/// O `Deserialize` é gerado; atributos extras entram antes do nome.
///
/// ```text
/// params! {
///     /// Busca.
///     #[derive(Hash)]
///     SearchParams, "/busca"
/// }
/// ```
#[cfg(feature = "axum-adapter")]
#[macro_export]
macro_rules! params {
    ($(#[$meta:meta])* $ty:ident, $path:literal $(,)?) => {
        $(#[$meta])*
        #[derive(Clone, Debug, $crate::__private::serde::Deserialize)]
        struct $ty;

        impl<S> $crate::__private::axum::extract::FromRequestParts<S> for $ty
        where
            S: Send + Sync,
        {
            type Rejection = $crate::error::RouteError;

            fn from_request_parts(
                _parts: &mut $crate::__private::http::request::Parts,
                _state: &S,
            ) -> impl ::core::future::Future<Output = Result<Self, Self::Rejection>> {
                ::core::future::ready(Ok(Self))
            }
        }

        impl $crate::contract::PathParams for $ty {
            const PATH: &'static str = $path;

            fn to_uri(&self) -> $crate::__private::http::Uri {
                $crate::__private::http::Uri::from_static($path)
            }
        }

        impl $crate::contract::sealed::Sealed for $ty {}
    };
}

/// Declara uma operação `GET` estática: struct de parâmetros, `PathParams`,
/// `Sealed` e `RouteSpec` com os defaults de leitura.
///
/// A forma curta usa `AUTH = Public`, `EFFECT = ReadOnly`, `CACHE = Private`,
/// `Body = ()`, `Output = axum::response::Response` e `Content-Type:
/// application/json`. A segunda forma troca só `Output` e `Content-Type`.
/// Qualquer outra política continua exigindo o `impl RouteSpec` explícito.
///
/// O tipo gerado é um struct unitário; o `Deserialize` vem dos atributos que o
/// chamador passa. O path não tem capturas: para `{id}`, declare o newtype.
///
/// ```text
/// get_route! {
///     /// Busca.
///     #[derive(Clone, Debug, serde::Deserialize)]
///     SearchParams, "/busca", "site.search"
/// }
/// ```
#[cfg(feature = "axum-adapter")]
#[macro_export]
macro_rules! get_route {
    ($(#[$meta:meta])* $ty:ident, $path:literal, $op:literal) => {
        $crate::get_route!(
            $(#[$meta])*
            $ty,
            $path,
            $op,
            output: $crate::__private::axum::response::Response,
            content_type: "application/json"
        );
    };
    (
        $(#[$meta:meta])*
        $ty:ident, $path:literal, $op:literal,
        output: $output:ty,
        content_type: $content_type:literal
    ) => {
        $(#[$meta])*
        struct $ty;

        impl<S> $crate::__private::axum::extract::FromRequestParts<S> for $ty
        where
            S: Send + Sync,
        {
            type Rejection = $crate::error::RouteError;

            fn from_request_parts(
                _parts: &mut $crate::__private::http::request::Parts,
                _state: &S,
            ) -> impl ::core::future::Future<Output = Result<Self, Self::Rejection>> {
                ::core::future::ready(Ok(Self))
            }
        }

        impl $crate::contract::PathParams for $ty {
            const PATH: &'static str = $path;

            fn to_uri(&self) -> $crate::__private::http::Uri {
                $crate::__private::http::Uri::from_static($path)
            }
        }

        impl $crate::contract::sealed::Sealed for $ty {}

        impl $crate::contract::RouteSpec for $ty {
            const OP: $crate::contract::OperationId =
                $crate::contract::OperationId::from_static($op);
            const METHOD: $crate::__private::http::Method =
                $crate::__private::http::Method::GET;
            const AUTH: $crate::contract::AuthRequirement =
                $crate::contract::AuthRequirement::Public;
            const EFFECT: $crate::contract::EffectClass =
                $crate::contract::EffectClass::ReadOnly;
            const CONTENT_TYPE: &'static str = $content_type;
            type Params = Self;
            type Body = ();
            type Output = $output;
        }
    };
}

/// Completa um tipo de parâmetros existente com `RouteSpec`.
///
/// O tipo precisa implementar `PathParams`, `Sealed`, `FromRequestParts` e
/// `DeserializeOwned`. A forma curta usa `GET`, `Public`, `ReadOnly`,
/// `Response` e `application/json`; a forma completa troca método, auth,
/// efeito, saída e content type.
///
/// ```text
/// route!(SearchParams, "site.search");
/// route! {
///     FormParams, "lab.form";
///     method: Method::POST,
///     auth: AuthRequirement::Public,
///     effect: EffectClass::Mutating,
///     output: Response,
///     content_type: "application/json",
/// }
/// ```
#[cfg(feature = "axum-adapter")]
#[macro_export]
macro_rules! route {
    ($ty:ty, $op:literal $(,)?) => {
        $crate::route! {
            $ty, $op;
            method: $crate::__private::http::Method::GET,
            auth: $crate::contract::AuthRequirement::Public,
            effect: $crate::contract::EffectClass::ReadOnly,
            body: (),
            output: $crate::__private::axum::response::Response,
            content_type: "application/json";
        }
    };
    ($ty:ty, $op:literal; $(const $name:ident : $kind:ty = $value:expr;)+) => {
        $crate::route! {
            $ty, $op;
            method: $crate::__private::http::Method::GET,
            auth: $crate::contract::AuthRequirement::Public,
            effect: $crate::contract::EffectClass::ReadOnly,
            body: (),
            output: $crate::__private::axum::response::Response,
            content_type: "application/json";
            $(const $name: $kind = $value;)+
        }
    };
    (
        $ty:ty, $op:literal;
        method: $method:expr,
        auth: $auth:expr,
        effect: $effect:expr,
        body: $body:ty,
        output: $output:ty,
        content_type: $content_type:literal;
        $(const $name:ident : $kind:ty = $value:expr;)*
    ) => {
        impl $crate::contract::RouteSpec for $ty {
            const OP: $crate::contract::OperationId =
                $crate::contract::OperationId::from_static($op);
            const METHOD: $crate::__private::http::Method = $method;
            const AUTH: $crate::contract::AuthRequirement = $auth;
            const EFFECT: $crate::contract::EffectClass = $effect;
            const CONTENT_TYPE: &'static str = $content_type;
            type Params = Self;
            type Body = $body;
            type Output = $output;
            $(const $name: $kind = $value;)*
        }
    };
}
