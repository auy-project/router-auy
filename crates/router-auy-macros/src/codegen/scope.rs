//! Expansão de `scope! { state: ..., routes: [...] }`.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::codegen::parser::ScopeArgs;

pub(crate) fn expand(args: ScopeArgs) -> TokenStream2 {
    let ScopeArgs {
        state,
        routes,
        with,
    } = args;
    let mut assertions = Vec::new();
    for (index, left) in routes.iter().enumerate() {
        for right in routes.iter().skip(index.saturating_add(1)) {
            assertions.push(quote! {
                const _: () = assert!(
                    !::router_auy::__private::route_meta_conflict(
                        <#left as ::router_auy::__private::TypedRoute>::META,
                        <#right as ::router_auy::__private::TypedRoute>::META,
                    ),
                    "rotas duplicadas: mesmo método e path"
                );
                const _: () = assert!(
                    !::router_auy::__private::route_op_conflict(
                        <#left as ::router_auy::__private::TypedRoute>::META,
                        <#right as ::router_auy::__private::TypedRoute>::META,
                    ),
                    "identificador de operação duplicado"
                );
            });
        }
    }
    let configs = with.iter().map(|call| quote!(routes = routes.#call;));
    let mounts = routes.iter().map(
        |route| quote!(routes = <#route as ::router_auy::__private::TypedRoute>::mount(routes);),
    );

    quote! {
        {
            #(#assertions)*
            let mut routes: ::router_auy::__private::Routes<_> =
                ::router_auy::__private::Routes::new(#state);
            #(#configs)*
            #(#mounts)*
            routes
        }
    }
}

#[cfg(test)]
mod tests {
    use super::expand;

    #[test]
    fn emits_const_conflict_assertions_and_mounts() {
        let Ok(parsed) =
            syn::parse_str::<crate::codegen::parser::ScopeArgs>("state: (), routes: [Alpha, Beta]")
        else {
            return;
        };
        let generated = expand(parsed).to_string();
        assert!(generated.contains("route_meta_conflict"), "{generated}");
        assert!(generated.contains("route_op_conflict"), "{generated}");
        assert!(generated.contains(":: META"), "{generated}");
        assert_eq!(generated.matches(":: mount (routes)").count(), 2);
    }
}
