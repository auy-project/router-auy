//! Expansão de `#[app]`.

use proc_macro2::{Delimiter, Group, TokenStream as TokenStream2, TokenTree};
use quote::quote;
use syn::{Error, ItemFn, Result, parse_quote};

use crate::codegen::middleware::wrapper_name;
use crate::codegen::parser::{AppArgs, ScopeArgs};

pub(crate) fn expand(args: AppArgs, mut item: ItemFn) -> Result<TokenStream2> {
    let AppArgs { middleware } = args;
    let mut wrappers = Vec::with_capacity(middleware.len());
    for path in &middleware {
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

    if !wrappers.is_empty() {
        let statements = &item.block.stmts;
        let injected = inject(quote!(#(#statements)*), &wrappers);
        *item.block = parse_quote!({ #injected });
    }

    let original = item.block.clone();
    *item.block = parse_quote!({ #original.finish() });
    Ok(quote!(#item))
}

/// Registra o middleware global antes de qualquer `mount`, tanto em `scope!`
/// quanto em construções manuais que chamam `Routes::new` diretamente.
fn inject(tokens: TokenStream2, wrappers: &[TokenStream2]) -> TokenStream2 {
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    let mut output = Vec::with_capacity(trees.len());
    let mut index = 0;
    while index < trees.len() {
        if is_scope_invocation(&trees, index)
            && let Some(TokenTree::Group(group)) = trees.get(index.saturating_add(2))
            && let Ok(mut args) = syn::parse2::<ScopeArgs>(group.stream())
        {
            args.with
                .push(parse_quote!(with_middleware([#(#wrappers),*])));
            let ScopeArgs {
                state,
                routes,
                with,
            } = args;
            let stream = quote! {
                state: #state,
                with: [#(#with),*],
                routes: [#(#routes),*],
            };
            let mut rewritten = Group::new(Delimiter::Brace, stream);
            rewritten.set_span(group.span());
            output.extend(
                trees
                    .get(index)
                    .into_iter()
                    .chain(trees.get(index.saturating_add(1)))
                    .cloned(),
            );
            output.push(TokenTree::Group(rewritten));
            index = index.saturating_add(3);
            continue;
        }
        if is_routes_constructor(&trees, index)
            && let Some(TokenTree::Group(group)) = trees.get(index.saturating_add(1))
        {
            output.extend(trees.get(index).cloned());
            let mut rewritten = Group::new(group.delimiter(), inject(group.stream(), wrappers));
            rewritten.set_span(group.span());
            output.push(TokenTree::Group(rewritten));
            output.extend(quote!(.with_middleware([#(#wrappers),*])));
            index = index.saturating_add(2);
            continue;
        }
        let Some(token) = trees.get(index) else {
            break;
        };
        let token = match token {
            TokenTree::Group(group) => {
                let mut rewritten = Group::new(group.delimiter(), inject(group.stream(), wrappers));
                rewritten.set_span(group.span());
                TokenTree::Group(rewritten)
            }
            other => other.clone(),
        };
        output.push(token);
        index = index.saturating_add(1);
    }
    output.into_iter().collect()
}

fn is_scope_invocation(trees: &[TokenTree], index: usize) -> bool {
    let Some(first) = trees.get(index) else {
        return false;
    };
    let Some(second) = trees.get(index.saturating_add(1)) else {
        return false;
    };
    let Some(third) = trees.get(index.saturating_add(2)) else {
        return false;
    };
    matches!(first, TokenTree::Ident(ident) if ident == "scope")
        && matches!(second, TokenTree::Punct(punct) if punct.as_char() == '!')
        && matches!(third, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace)
}

fn is_routes_constructor(trees: &[TokenTree], index: usize) -> bool {
    let Some(first) = trees.get(index) else {
        return false;
    };
    let Some(second) = trees.get(index.saturating_add(1)) else {
        return false;
    };
    matches!(first, TokenTree::Ident(ident) if ident == "new")
        && matches!(second, TokenTree::Group(group) if group.delimiter() == Delimiter::Parenthesis)
        && preceded_by_routes(trees, index)
}

fn preceded_by_routes(trees: &[TokenTree], index: usize) -> bool {
    let mut cursor = index;
    let mut separators: u8 = 0;
    while cursor > 0 {
        cursor = cursor.saturating_sub(1);
        let Some(token) = trees.get(cursor) else {
            return false;
        };
        match token {
            TokenTree::Punct(punct) if punct.as_char() == ':' => {
                separators = separators.saturating_add(1);
            }
            TokenTree::Ident(ident) => return ident == "Routes" && separators == 2,
            _ => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::expand;

    #[test]
    fn registers_global_middleware_inside_scope_before_mount() {
        let Ok(item) = syn::parse_str::<syn::ItemFn>(
            "fn app() -> Result<App, RouteError> { scope! { state: (), routes: [Search] } }",
        ) else {
            return;
        };
        let Ok(args) =
            syn::parse_str::<crate::codegen::parser::AppArgs>("middleware = [auth::check]")
        else {
            return;
        };
        let Ok(generated) = expand(args, item) else {
            return;
        };
        let generated = generated.to_string();
        assert!(
            generated.contains("auth :: __router_auy_middleware_check"),
            "{generated}"
        );
        assert!(generated.contains("with_middleware"), "{generated}");
        assert!(generated.contains("routes : [Search]"), "{generated}");
        assert!(!generated.contains("let routes ="), "{generated}");
    }

    #[test]
    fn registers_global_middleware_after_manual_constructor() {
        let Ok(item) = syn::parse_str::<syn::ItemFn>(
            "fn app() -> Routes<()> { ::router_auy::__private::Routes::new(()).mount(handler) }",
        ) else {
            return;
        };
        let Ok(args) = syn::parse_str::<crate::codegen::parser::AppArgs>("middleware = [check]")
        else {
            return;
        };
        let Ok(generated) = expand(args, item) else {
            return;
        };
        let generated = generated.to_string();
        assert!(
            generated.contains("Routes :: new (()) . with_middleware"),
            "{generated}"
        );
    }

    #[test]
    fn without_middleware_keeps_the_direct_finish() {
        let Ok(item) = syn::parse_str::<syn::ItemFn>(
            "fn app() -> Result<App, RouteError> { scope! { state: (), routes: [Search] } }",
        ) else {
            return;
        };
        let Ok(args) = syn::parse_str::<crate::codegen::parser::AppArgs>("") else {
            return;
        };
        let Ok(generated) = expand(args, item) else {
            return;
        };
        let generated = generated.to_string();
        assert!(!generated.contains("with_middleware"), "{generated}");
        assert!(generated.contains("finish ()"), "{generated}");
    }
}
