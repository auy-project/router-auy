//! Geração da URI e do extrator de parâmetros do path.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::LitStr;

pub(super) fn build_to_uri(
    path: &str,
    captures: &[&str],
    fields: &[TokenStream2],
    span: proc_macro2::Span,
) -> TokenStream2 {
    if captures.is_empty() {
        return quote!(::router_auy::__private::http::Uri::from_static(Self::PATH));
    }
    let mut format = path.to_owned();
    for capture in captures {
        format = format.replace(&format!("{{{capture}}}"), "{}");
    }
    let format = LitStr::new(&format, span);
    let values = fields
        .iter()
        .map(|field| quote!(encode(&::std::string::ToString::to_string(&self.#field))));
    quote! {
        fn encode(value: &str) -> ::std::string::String {
            let mut out = ::std::string::String::with_capacity(value.len());
            for byte in value.bytes() {
                match byte {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                        out.push(::core::char::from_u32(u32::from(byte)).unwrap_or('?'));
                    }
                    _ => {
                        out.push('%');
                        out.push(::core::char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
                        out.push(::core::char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
                    }
                }
            }
            out
        }
        let uri = ::std::format!(#format, #(#values),*);
        ::router_auy::__private::http::Uri::try_from(uri)
            .unwrap_or_else(|_| ::router_auy::__private::http::Uri::from_static(Self::PATH))
    }
}

pub(super) fn build_extractor(captures: &[&str], field_names: &[String], op: &str) -> TokenStream2 {
    if captures.is_empty() {
        return quote!(::core::future::ready(::core::result::Result::Ok(Self)));
    }
    let field = field_names.first().map_or("path", String::as_str);
    quote! {
        let extracted = <::router_auy::__private::axum::extract::Path<Self>
            as ::router_auy::__private::axum::extract::FromRequestParts<S>>
            ::from_request_parts(parts, state);
        async move {
            match extracted.await {
                ::core::result::Result::Ok(::router_auy::__private::axum::extract::Path(params)) => {
                    ::core::result::Result::Ok(params)
                }
                ::core::result::Result::Err(_) => {
                    ::core::result::Result::Err(::router_auy::error::RouteError::InvalidParams {
                        op: ::router_auy::contract::OperationId::from_static(#op),
                        field: #field,
                    })
                }
            }
        }
    }
}
