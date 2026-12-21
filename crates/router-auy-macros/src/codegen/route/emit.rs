//! Emissão dos tokens auxiliares da expansão de rota.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Error, ItemStruct, Path, Result, Type};

use crate::codegen::middleware::wrapper_name;

pub(super) fn output_wrapper(
    handler: &Path,
    item: &ItemStruct,
    output: Option<&Type>,
) -> (TokenStream2, TokenStream2) {
    let Some(output) = output else {
        return (quote!(#handler), quote!());
    };
    let (impl_generics, type_generics, where_clause) = item.generics.split_for_impl();
    let name = &item.ident;
    let name_text = name.to_string();
    let base = name_text.strip_prefix("r#").unwrap_or(&name_text);
    let wrapper = format_ident!("__router_auy_output_{base}");
    let generated = quote! {
        #[doc(hidden)]
        async fn #wrapper #impl_generics(
            ctx: ::router_auy::__private::Ctx<#name #type_generics>,
        ) -> ::router_auy::__private::RouteResult #where_clause {
            match #handler(ctx).await {
                ::core::result::Result::Ok(value) => ::core::result::Result::Ok(
                    ::router_auy::__private::axum::response::IntoResponse::into_response(
                        <#output as ::router_auy::contract::Project>::project(value),
                    ),
                ),
                ::core::result::Result::Err(error) => ::core::result::Result::Err(error),
            }
        }
    };
    (quote!(#wrapper), generated)
}

pub(super) fn route_middleware(middleware: &[Path]) -> Result<TokenStream2> {
    let mut wrappers = Vec::with_capacity(middleware.len());
    for path in middleware {
        match wrapper_name(path) {
            Some(wrapper) => wrappers.push(quote!(#wrapper())),
            None => {
                return Err(Error::new_spanned(
                    path,
                    "middleware deve ser `nome` ou `modulo::nome` de uma função anotada com \
                     #[middleware], sem argumentos de tipo ou caminhos qualificados por tipo",
                ));
            }
        }
    }
    if wrappers.is_empty() {
        Ok(quote!())
    } else {
        Ok(quote!(.with_route_middleware([#(#wrappers),*])))
    }
}
