//! Parsing dos argumentos das anotações `route`, `app`, `middleware` e `scope!`.

use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Error, Expr, Ident, LitStr, Path, Result, Token, Type, bracketed};

use super::METHODS;
use super::options::{APP_OPTIONS, AppArgs, NoArgs, ROUTE_OPTIONS, RouteArgs, ScopeArgs};
use super::parsers::{
    parse_auth, parse_budget, parse_cache, parse_cookie, parse_cookies, parse_corp, parse_csp,
    parse_csrf, parse_effect, parse_eq, parse_form_method, parse_handler, parse_origins,
    parse_path_list, parse_referrer_policy, parse_str_list,
};
use crate::codegen::path::handler_name;

impl Parse for NoArgs {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if !input.is_empty() {
            return Err(Error::new(
                input.span(),
                "`middleware` não aceita opções; use #[middleware] sobre `async fn`",
            ));
        }
        Ok(Self)
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "parser lê as opções aditivas numa sequência linear"
)]
impl Parse for RouteArgs {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let method: Ident = input.parse()?;
        let method = method.to_string().to_ascii_uppercase();
        if !METHODS.contains(&method.as_str()) {
            return Err(Error::new(
                input.span(),
                format!(
                    "método HTTP inválido `{method}`; use um de {}",
                    METHODS.join(", ")
                ),
            ));
        }
        input.parse::<Token![,]>()?;
        let path: LitStr = input.parse()?;
        input.parse::<Token![,]>()?;
        let op: LitStr = input.parse()?;
        let mut handler: Option<Path> = None;
        let mut middleware = Vec::new();
        let mut auth = None;
        let mut effect = None;
        let mut cache = None;
        let mut origins = None;
        let mut budget = None;
        let mut timeout = None;
        let mut body = None;
        let mut body_decoder = None;
        let mut query = None;
        let mut output = None;

        let mut last_modified = None;
        let mut handler_cache = None;
        let mut head_static = None;
        let mut content_type = None;
        let mut vary = None;
        let mut cookie = None;
        let mut cookies = None;
        let mut form_method = None;
        let mut csp = None;
        let mut preload = None;
        let mut indexable = None;
        let mut cors_credentials = None;
        let mut cors_expose = None;
        let mut cors_allow_headers = None;
        let mut csrf = None;
        let mut referrer_policy = None;
        let mut corp = None;
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "handler" => {
                    parse_eq(input)?;
                    handler = Some(parse_handler(input)?);
                }
                "body" => {
                    parse_eq(input)?;
                    body = Some(input.parse()?);
                }
                "body_decoder" => {
                    parse_eq(input)?;
                    body_decoder = Some(input.parse()?);
                }
                "query" => {
                    parse_eq(input)?;
                    query = Some(input.parse()?);
                }
                "output" => {
                    parse_eq(input)?;
                    output = Some(input.parse()?);
                }
                "middleware" => {
                    parse_eq(input)?;
                    middleware = parse_path_list(input)?;
                }
                "auth" => {
                    parse_eq(input)?;
                    auth = Some(parse_auth(input)?);
                }
                "effect" => {
                    parse_eq(input)?;
                    effect = Some(parse_effect(input)?);
                }
                "cache" => {
                    parse_eq(input)?;
                    cache = Some(parse_cache(input)?);
                }
                "origins" => {
                    parse_eq(input)?;
                    origins = Some(parse_origins(input)?);
                }
                "cors_credentials" => {
                    parse_eq(input)?;
                    cors_credentials = Some(input.parse()?);
                }
                "cors_expose" => {
                    parse_eq(input)?;
                    cors_expose = Some(parse_str_list(input)?);
                }
                "cors_allow_headers" => {
                    parse_eq(input)?;
                    cors_allow_headers = Some(parse_str_list(input)?);
                }
                "csrf" => {
                    parse_eq(input)?;
                    csrf = Some(parse_csrf(input)?);
                }
                "referrer_policy" => {
                    parse_eq(input)?;
                    referrer_policy = Some(parse_referrer_policy(input)?);
                }
                "corp" => {
                    parse_eq(input)?;
                    corp = Some(parse_corp(input)?);
                }
                "budget" => {
                    parse_eq(input)?;
                    budget = Some(parse_budget(input)?);
                }
                "timeout" => {
                    parse_eq(input)?;
                    timeout = Some(input.parse()?);
                }
                "last_modified" => {
                    parse_eq(input)?;
                    last_modified = Some(input.parse()?);
                }
                "handler_cache" => {
                    parse_eq(input)?;
                    handler_cache = Some(input.parse()?);
                }
                "head_static" => {
                    parse_eq(input)?;
                    head_static = Some(input.parse()?);
                }
                "content_type" => {
                    parse_eq(input)?;
                    content_type = Some(input.parse()?);
                }
                "vary" => {
                    parse_eq(input)?;
                    vary = Some(parse_str_list(input)?);
                }
                "cookie" => {
                    parse_eq(input)?;
                    cookie = Some(parse_cookie(input)?);
                }
                "cookies" => {
                    parse_eq(input)?;
                    cookies = Some(parse_cookies(input)?);
                }
                "form_method" => {
                    parse_eq(input)?;
                    form_method = Some(parse_form_method(input)?);
                }
                "csp" => {
                    parse_eq(input)?;
                    csp = Some(parse_csp(input)?);
                }
                "preload" => {
                    parse_eq(input)?;
                    preload = Some(parse_str_list(input)?);
                }
                "indexable" => {
                    parse_eq(input)?;
                    indexable = Some(input.parse()?);
                }
                _ => {
                    return Err(Error::new(
                        key.span(),
                        format!("opção `route` desconhecida; válidas: {ROUTE_OPTIONS}"),
                    ));
                }
            }
        }

        let handler = handler.unwrap_or_else(|| {
            let name = Ident::new(&handler_name(&op.value()), op.span());
            syn::parse_quote!(#name)
        });
        Ok(Self {
            method,
            path,
            op,
            handler,
            middleware,
            auth,
            effect,
            cache,
            origins,
            budget,
            timeout,
            body,
            body_decoder,
            query,
            output,
            last_modified,
            handler_cache,
            head_static,
            content_type,
            vary,
            cookie,
            cookies,
            form_method,
            csp,
            preload,
            indexable,
            cors_credentials,
            cors_expose,
            cors_allow_headers,
            csrf,
            referrer_policy,
            corp,
        })
    }
}

impl Parse for AppArgs {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut middleware = Vec::new();
        while !input.is_empty() {
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "middleware" => {
                    parse_eq(input)?;
                    middleware = parse_path_list(input)?;
                }
                _ => {
                    return Err(Error::new(
                        key.span(),
                        format!("opção `app` desconhecida; válidas: {APP_OPTIONS}"),
                    ));
                }
            }
            if input.is_empty() {
                break;
            }
            input.parse::<Token![,]>()?;
        }
        Ok(Self { middleware })
    }
}

impl Parse for ScopeArgs {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let state_key: Ident = input.parse()?;
        if state_key != "state" {
            return Err(Error::new(state_key.span(), "esperado `state: expressão`"));
        }
        input.parse::<Token![:]>()?;
        let state: Expr = input.parse()?;
        let mut routes = Vec::new();
        let mut with = Vec::new();
        let mut saw_routes = false;

        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            input.parse::<Token![:]>()?;
            match key.to_string().as_str() {
                "routes" => {
                    let list;
                    bracketed!(list in input);
                    routes = Punctuated::<Type, Token![,]>::parse_terminated(&list)?
                        .into_iter()
                        .collect();
                    saw_routes = true;
                }
                "with" => {
                    let list;
                    bracketed!(list in input);
                    with = Punctuated::<Expr, Token![,]>::parse_terminated(&list)?
                        .into_iter()
                        .collect();
                }
                other => {
                    return Err(Error::new(
                        key.span(),
                        format!("chave desconhecida `{other}`; use `routes` ou `with`"),
                    ));
                }
            }
        }
        if !saw_routes {
            return Err(Error::new(
                input.span(),
                "scope! exige `routes: [Tipo, ...]`",
            ));
        }
        Ok(Self {
            state,
            routes,
            with,
        })
    }
}
