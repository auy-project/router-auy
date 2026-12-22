//! Coordenação da expansão de `#[route]`.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Error, ItemStruct, LitStr, Result, parse_quote};

use crate::codegen::parser::RouteArgs;
use crate::codegen::path::{captures, normalize_path, validate_path};

use super::fields::{derives_deserialize, has_rename_all, resolve_fields};
use super::policy::{PolicyOptions, PolicyTokens, policy_tokens};
use super::uri::{build_extractor, build_to_uri};

#[expect(
    clippy::too_many_lines,
    reason = "geração das impls é uma sequência linear de contratos"
)]
pub(crate) fn expand(args: RouteArgs, mut item: ItemStruct) -> Result<TokenStream2> {
    let RouteArgs {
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
    } = args;
    let PolicyTokens {
        auth,
        effect,
        cache,
        origins,
        budget,
        timeout,
        vary,
        preload,
        handler_cache,
        head_static,
        indexable,
        content_type,
        cookie,
        cookies,
        form_method,
        csp,
        csrf,
        referrer_policy,
        corp,
    } = policy_tokens(
        &method,
        PolicyOptions {
            auth,
            effect,
            cache,
            origins,
            budget,
            timeout,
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
        },
    );
    if body_decoder.is_some() && body.is_none() {
        return Err(Error::new(
            path.span(),
            "`body_decoder` exige `body = TYPE`",
        ));
    }

    validate_path(&path.value()).map_err(|error| Error::new(path.span(), error.to_string()))?;
    let declared_body = body.is_some();
    let declared_query = query.is_some();
    let body = body.map_or_else(|| quote!(()), |body| quote!(#body));
    let query = query.map_or_else(|| quote!(()), |query| quote!(#query));
    let body_decoder = body_decoder.map_or_else(
        || quote!(::core::option::Option::None),
        |decoder| quote!(::core::option::Option::Some(#decoder)),
    );

    let normalized = normalize_path(&path.value());
    let path_literal = LitStr::new(&normalized, path.span());
    let captures = captures(&normalized);
    let method_ident = format_ident!("{method}");
    let op_value = op.value();

    let inject_rename_all = captures
        .iter()
        .any(|name| name.chars().any(|character| character.is_ascii_uppercase()))
        && derives_deserialize(&item)
        && !has_rename_all(&item);
    if inject_rename_all {
        item.attrs
            .push(parse_quote!(#[serde(rename_all = "camelCase")]));
    }

    let resolved = resolve_fields(&item.fields, &captures)?;
    let field_tokens: Vec<TokenStream2> = resolved.iter().map(|(token, _)| token.clone()).collect();
    let field_names: Vec<String> = resolved.iter().map(|(_, name)| name.clone()).collect();
    let to_uri = build_to_uri(&normalized, &captures, &field_tokens, path.span());
    let extractor = build_extractor(&captures, &field_names, &op_value);
    let name = item.ident.clone();
    let (impl_generics, type_generics, where_clause) = item.generics.split_for_impl();
    let mut extract_generics = item.generics.clone();
    extract_generics.params.insert(0, parse_quote!(S));
    let (extract_impl_generics, _, _) = extract_generics.split_for_impl();

    let output_type = output.as_ref().map_or_else(
        || quote!(::router_auy::__private::axum::response::Response),
        |output| quote!(#output),
    );
    let (mount_handler, output_wrapper) =
        super::emit::output_wrapper(&handler, &item, output.as_ref());
    let extra_predicates = where_clause.map(|clause| quote!(, #clause.predicates));
    let route_middleware = super::emit::route_middleware(&middleware)?;

    Ok(quote! {
        #item
        #output_wrapper

        impl #impl_generics ::router_auy::contract::sealed::Sealed
            for #name #type_generics #where_clause {}

        impl #impl_generics ::router_auy::contract::PathParams
            for #name #type_generics #where_clause
        {
            const PATH: &'static str = #path_literal;

            fn to_uri(&self) -> ::router_auy::__private::http::Uri {
                #to_uri
            }
        }

        impl #extract_impl_generics ::router_auy::__private::axum::extract::FromRequestParts<S>
            for #name #type_generics
        where
            S: Send + Sync #extra_predicates
        {
            type Rejection = ::router_auy::error::RouteError;

            fn from_request_parts(
                parts: &mut ::router_auy::__private::http::request::Parts,
                state: &S,
            ) -> impl ::core::future::Future<Output = ::core::result::Result<Self, Self::Rejection>> {
                #extractor
            }
        }

        impl #impl_generics ::router_auy::contract::RouteSpec
            for #name #type_generics #where_clause
        {
            const OP: ::router_auy::contract::OperationId =
                ::router_auy::contract::OperationId::from_static(#op);
            const METHOD: ::router_auy::__private::http::Method =
                ::router_auy::__private::http::Method::#method_ident;
            const AUTH: ::router_auy::contract::AuthRequirement = #auth;
            const EFFECT: ::router_auy::contract::EffectClass = #effect;
            const CACHE: ::router_auy::contract::CachePlan = #cache;
            const VARY: &'static [&'static str] = #vary;
            const COOKIE: ::router_auy::contract::CookiePolicy = #cookie;
            const COOKIES: &'static [::router_auy::contract::CookiePolicy] = #cookies;
            const CSP: ::router_auy::contract::Csp = #csp;
            const CSRF: ::router_auy::contract::CsrfRoute = #csrf;
            const REFERRER_POLICY: ::router_auy::contract::ReferrerPolicy = #referrer_policy;
            const CROSS_ORIGIN_RESOURCE_POLICY: ::core::option::Option<
                ::router_auy::contract::CrossOriginResourcePolicy
            > = #corp;
            const CONTENT_TYPE: &'static str = #content_type;
            const HEAD_STATIC: bool = #head_static;
            const HANDLER_CACHE: bool = #handler_cache;
            const FORM_METHOD: ::router_auy::contract::FormMethod = #form_method;
            const PRELOAD: &'static [&'static str] = #preload;
            const INDEXABLE: bool = #indexable;
            const ORIGINS: ::router_auy::contract::OriginPolicy = #origins;
            const BUDGET: ::router_auy::contract::Budget = #budget;
            const TIMEOUT: ::core::option::Option<::core::time::Duration> = #timeout;
            type Params = Self;
            type Body = #body;
            type Query = #query;
            type Output = #output_type;
            const DECLARED_BODY: bool = #declared_body;
            const BODY_DECODER: ::core::option::Option<
                ::router_auy::contract::BodyDecoder<Self::Body>,
            > = #body_decoder;
            const DECLARED_QUERY: bool = #declared_query;
        }

        impl #impl_generics ::router_auy::__private::TypedRoute
            for #name #type_generics #where_clause
        {
            const META: ::router_auy::__private::RouteMeta = ::router_auy::__private::RouteMeta {
                method: #method,
                path: #path_literal,
                op: #op,
            };

            fn mount<S: Clone + Send + Sync + 'static>(
                routes: ::router_auy::__private::Routes<S>,
            ) -> ::router_auy::__private::Routes<S> {
                routes #route_middleware .mount(#mount_handler)
            }
        }
    })
}
