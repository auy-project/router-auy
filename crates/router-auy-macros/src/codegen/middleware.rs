//! Expansão de `#[middleware]`.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Ident, ItemFn, Path};

/// Caminho da função oculta gerada para um middleware, preservando os módulos.
pub(crate) fn wrapper_name(path: &Path) -> Option<Path> {
    if path
        .segments
        .iter()
        .any(|segment| !matches!(segment.arguments, syn::PathArguments::None))
    {
        return None;
    }
    let mut wrapper = path.clone();
    let last = wrapper.segments.last_mut()?;
    last.ident = wrapper_ident(&last.ident);
    Some(wrapper)
}

fn wrapper_ident(ident: &Ident) -> Ident {
    let name = ident.to_string();
    let name = name.strip_prefix("r#").unwrap_or(&name);
    format_ident!("__router_auy_middleware_{name}")
}

pub(crate) fn expand(item: ItemFn) -> TokenStream2 {
    let name = item.sig.ident.clone();
    let wrapper = wrapper_ident(&name);
    let visibility = item.vis.clone();

    quote! {
        #item

        #[doc(hidden)]
        #visibility fn #wrapper() -> ::router_auy::__private::ErasedMiddleware {
            |request| ::std::boxed::Box::pin(#name(request))
        }
    }
}

#[cfg(test)]
mod tests {
    use quote::ToTokens;

    use super::wrapper_name;

    #[test]
    fn preserves_qualified_module_prefixes() {
        let Ok(path) = syn::parse_str::<syn::Path>("auth::check") else {
            return;
        };
        assert_eq!(
            wrapper_name(&path).map(|wrapper| wrapper.to_token_stream().to_string()),
            Some("auth :: __router_auy_middleware_check".to_owned())
        );
        let Ok(path) = syn::parse_str::<syn::Path>("::site::auth::check") else {
            return;
        };
        assert_eq!(
            wrapper_name(&path).map(|wrapper| wrapper.to_token_stream().to_string()),
            Some(":: site :: auth :: __router_auy_middleware_check".to_owned())
        );
    }

    #[test]
    fn rejects_paths_that_cannot_name_a_wrapper() {
        for source in ["auth::check::<T>", "<Auth as Check>::check", "auth::"] {
            let Ok(path) = syn::parse_str::<syn::Path>(source) else {
                continue;
            };
            assert!(wrapper_name(&path).is_none(), "{source}");
        }
    }
}
