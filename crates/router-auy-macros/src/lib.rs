#![allow(
    clippy::redundant_pub_crate,
    reason = "módulos e itens internos da crate de macros são visíveis só para a ponte proc-macro"
)]
//! Ponte proc-macro das anotações do `router-auy`.
//!
//! Parser, validação e codegen vivem em `codegen`, módulo privado desta crate.
//! Aqui só traduzimos `syn::Error` em `compile_error!`, acrescentando as opções válidas.

mod codegen;
extern crate proc_macro;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;

fn expand(result: syn::Result<TokenStream2>, options: &str) -> TokenStream {
    match result {
        Ok(tokens) => tokens.into(),
        Err(error) => {
            let message = format!("{error}; opções válidas: {options}");
            syn::Error::new(error.span(), message)
                .to_compile_error()
                .into()
        }
    }
}

/// Declara uma operação tipada: `#[route(GET, "/busca", "site.search")]`.
#[proc_macro_attribute]
pub fn route(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let result = codegen::route(attribute.into(), item.into());
    expand(result, codegen::ROUTE_OPTIONS)
}

/// Transforma `async fn` em middleware erased: `#[middleware]`.
#[proc_macro_attribute]
pub fn middleware(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let result = codegen::middleware(attribute.into(), item.into());
    expand(result, "sem opções; use #[middleware] sobre async fn")
}

/// Fecha o builder do app com middleware global: `#[app(middleware = [..])]`.
#[proc_macro_attribute]
pub fn app(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let result = codegen::app(attribute.into(), item.into());
    expand(result, codegen::APP_OPTIONS)
}

/// Compõe rotas com asserções de conflito em compile time.
#[proc_macro]
pub fn scope(input: TokenStream) -> TokenStream {
    let result = codegen::scope(input.into());
    expand(
        result,
        "state: expressão, with: [config, ...], routes: [Tipo, ...]",
    )
}
