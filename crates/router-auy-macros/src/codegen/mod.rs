//! Parser e gerador de código das anotações do `router-auy`.
//!
//! Módulo privado da crate `router-auy-macros`: a ponte proc-macro converte
//! os erros [`syn::Error`] em `compile_error!` e expõe as anotações ao usuário.

pub(crate) mod app;
pub(crate) mod middleware;
pub(crate) mod parser;
pub(crate) mod path;
pub(crate) mod route;
pub(crate) mod scope;

pub(crate) use parser::{APP_OPTIONS, ROUTE_OPTIONS};
use proc_macro2::TokenStream;
use syn::{ItemFn, ItemStruct, Result};

/// Expande `#[route(METHOD, PATH, OP, ...)]` sobre a struct de parâmetros.
pub(crate) fn route(attribute: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let arguments = syn::parse2(attribute)?;
    let item: ItemStruct = syn::parse2(item)?;
    route::expand(arguments, item)
}

/// Expande `#[middleware]` sobre uma função assíncrona de middleware.
pub(crate) fn middleware(attribute: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let _: parser::NoArgs = syn::parse2(attribute)?;
    let item: ItemFn = syn::parse2(item)?;
    Ok(middleware::expand(item))
}

/// Expande `#[app(middleware = [...])]` sobre o construtor do app.
pub(crate) fn app(attribute: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let arguments = syn::parse2(attribute)?;
    let item: ItemFn = syn::parse2(item)?;
    app::expand(arguments, item)
}

/// Expande `scope! { state: expr, routes: [Tipo, ...] }`.
pub(crate) fn scope(input: TokenStream) -> Result<TokenStream> {
    Ok(scope::expand(syn::parse2(input)?))
}

#[cfg(test)]
mod meta_tests {
    /// Espelho dos metadados do contrato, para testar a semântica de conflito
    /// usada pelas asserções constantes geradas por `scope!`.
    #[derive(Clone, Copy)]
    struct RouteMeta {
        method: &'static str,
        path: &'static str,
        op: &'static str,
    }

    const fn equal(left: &str, right: &str) -> bool {
        let left = left.as_bytes();
        let right = right.as_bytes();
        if left.len() != right.len() {
            return false;
        }
        let mut index = 0;
        while index < left.len() {
            if left[index] != right[index] {
                return false;
            }
            index = index.saturating_add(1);
        }
        true
    }

    const fn route_meta_conflict(a: RouteMeta, b: RouteMeta) -> bool {
        if !equal(a.path, b.path) {
            return false;
        }
        equal(a.method, b.method)
            || (equal(a.method, "GET") && equal(b.method, "HEAD"))
            || (equal(a.method, "HEAD") && equal(b.method, "GET"))
    }

    const fn route_op_conflict(a: RouteMeta, b: RouteMeta) -> bool {
        equal(a.op, b.op)
    }

    const LIST: RouteMeta = RouteMeta {
        method: "GET",
        path: "/item/{id}",
        op: "site.item.get",
    };
    const HEAD: RouteMeta = RouteMeta {
        method: "HEAD",
        path: "/item/{id}",
        op: "site.item.head",
    };
    const OTHER: RouteMeta = RouteMeta {
        method: "POST",
        path: "/item/{id}",
        op: "site.item.post",
    };
    const OTHER_PATH: RouteMeta = RouteMeta {
        method: "GET",
        path: "/item/{id}/edit",
        op: "site.item.edit",
    };
    const SAME_OP: RouteMeta = RouteMeta {
        method: "GET",
        path: "/outro",
        op: "site.item.get",
    };

    #[test]
    fn conflict_detects_same_method_and_path() {
        assert!(route_meta_conflict(LIST, LIST));
        assert!(!route_meta_conflict(LIST, OTHER));
        assert!(!route_meta_conflict(LIST, OTHER_PATH));
    }

    #[test]
    fn conflict_detects_get_head_pair() {
        assert!(route_meta_conflict(LIST, HEAD));
        assert!(route_meta_conflict(HEAD, LIST));
    }

    #[test]
    fn operation_conflict_is_path_independent() {
        assert!(route_op_conflict(LIST, SAME_OP));
        assert!(!route_op_conflict(LIST, OTHER));
    }
}
