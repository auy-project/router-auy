//! Inspeção dos campos da struct de parâmetros e das capturas do path.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Error, Fields, ItemStruct, Meta, Path, Result, Token};

use crate::codegen::path::camel_to_snake;

pub(super) fn derives_deserialize(item: &ItemStruct) -> bool {
    item.attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("derive"))
        .any(|attribute| match &attribute.meta {
            Meta::List(list) => list
                .parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                .is_ok_and(|paths| {
                    paths.iter().any(|path| {
                        path.segments
                            .last()
                            .is_some_and(|segment| segment.ident == "Deserialize")
                    })
                }),
            _ => false,
        })
}

pub(super) fn has_rename_all(item: &ItemStruct) -> bool {
    item.attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("serde"))
        .any(|attribute| {
            let mut found = false;
            let _unused = attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("rename_all") {
                    found = true;
                }
                Ok(())
            });
            found
        })
}

pub(super) fn resolve_fields(
    fields: &Fields,
    captures: &[&str],
) -> Result<Vec<(TokenStream2, String)>> {
    match fields {
        Fields::Unit if captures.is_empty() => Ok(Vec::new()),
        Fields::Unit => Err(Error::new_spanned(
            fields,
            "a struct de parâmetros precisa de campos para as capturas do path",
        )),
        Fields::Named(named) => captures
            .iter()
            .map(|capture| {
                let snake = camel_to_snake(capture);
                named
                    .named
                    .iter()
                    .find_map(|field| {
                        let ident = field.ident.as_ref()?;
                        (ident == capture || ident == &snake)
                            .then(|| (quote!(#ident), ident.to_string()))
                    })
                    .ok_or_else(|| {
                        Error::new_spanned(
                            named,
                            format!("captura `{capture}` sem campo correspondente"),
                        )
                    })
            })
            .collect(),
        Fields::Unnamed(unnamed) => {
            if unnamed.unnamed.len() < captures.len() {
                return Err(Error::new_spanned(
                    unnamed,
                    "capturas do path excedem o número de campos da struct",
                ));
            }
            Ok(captures
                .iter()
                .enumerate()
                .map(|(index, capture)| (quote!(#index), camel_to_snake(capture)))
                .collect())
        }
    }
}
