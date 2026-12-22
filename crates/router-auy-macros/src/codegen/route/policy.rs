//! Cálculo das constantes de política de resposta emitidas em `RouteSpec`.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Expr, LitBool, LitInt, LitStr};

use crate::codegen::parser::{
    AuthOption, BudgetOption, CacheOption, CookieOption, CorpOption, CspOption, CsrfOption,
    EffectOption, FormMethodOption, ReferrerPolicyOption,
};

pub(super) struct PolicyOptions {
    pub(super) auth: Option<AuthOption>,
    pub(super) effect: Option<EffectOption>,
    pub(super) cache: Option<CacheOption>,
    pub(super) origins: Option<Vec<LitStr>>,
    pub(super) budget: Option<BudgetOption>,
    pub(super) timeout: Option<Expr>,
    pub(super) last_modified: Option<LitInt>,
    pub(super) handler_cache: Option<LitBool>,
    pub(super) head_static: Option<LitBool>,
    pub(super) content_type: Option<LitStr>,
    pub(super) vary: Option<Vec<LitStr>>,
    pub(super) cookie: Option<LitStr>,
    pub(super) cookies: Option<Vec<CookieOption>>,
    pub(super) form_method: Option<FormMethodOption>,
    pub(super) csp: Option<CspOption>,
    pub(super) preload: Option<Vec<LitStr>>,
    pub(super) indexable: Option<LitBool>,
    pub(super) cors_credentials: Option<LitBool>,
    pub(super) cors_expose: Option<Vec<LitStr>>,
    pub(super) cors_allow_headers: Option<Vec<LitStr>>,
    pub(super) csrf: Option<CsrfOption>,
    pub(super) referrer_policy: Option<ReferrerPolicyOption>,
    pub(super) corp: Option<CorpOption>,
}

pub(super) struct PolicyTokens {
    pub(super) auth: TokenStream2,
    pub(super) effect: TokenStream2,
    pub(super) cache: TokenStream2,
    pub(super) origins: TokenStream2,
    pub(super) budget: TokenStream2,
    pub(super) timeout: TokenStream2,
    pub(super) vary: TokenStream2,
    pub(super) preload: TokenStream2,
    pub(super) handler_cache: TokenStream2,
    pub(super) head_static: TokenStream2,
    pub(super) indexable: TokenStream2,
    pub(super) content_type: TokenStream2,
    pub(super) cookie: TokenStream2,
    pub(super) cookies: TokenStream2,
    pub(super) form_method: TokenStream2,
    pub(super) csp: TokenStream2,
    pub(super) csrf: TokenStream2,
    pub(super) referrer_policy: TokenStream2,
    pub(super) corp: TokenStream2,
}

struct AccessPolicy {
    auth: TokenStream2,
    effect: TokenStream2,
    public_cache: bool,
}

fn access_policy(
    method: &str,
    auth: Option<AuthOption>,
    effect: Option<EffectOption>,
) -> AccessPolicy {
    let auth = auth.unwrap_or(AuthOption::Authenticated);
    let default_effect = if matches!(method, "GET" | "HEAD" | "OPTIONS") {
        EffectOption::ReadOnly
    } else {
        EffectOption::Mutating
    };
    let effect = effect.unwrap_or(default_effect);
    let public_cache = matches!(method, "GET" | "HEAD")
        && matches!(auth, AuthOption::Public)
        && matches!(effect, EffectOption::ReadOnly);
    let auth = match auth {
        AuthOption::Public => quote!(::router_auy::contract::AuthRequirement::Public),
        AuthOption::Authenticated => {
            quote!(::router_auy::contract::AuthRequirement::Authenticated)
        }
    };
    let effect = match effect {
        EffectOption::ReadOnly => quote!(::router_auy::contract::EffectClass::ReadOnly),
        EffectOption::Mutating => quote!(::router_auy::contract::EffectClass::Mutating),
        EffectOption::Consequential => {
            quote!(::router_auy::contract::EffectClass::Consequential)
        }
    };
    AccessPolicy {
        auth,
        effect,
        public_cache,
    }
}

fn cache_policy(
    cache: Option<CacheOption>,
    last_modified: Option<LitInt>,
    public_cache: bool,
) -> TokenStream2 {
    const MAX_SHORT_CACHE_SECS: u64 = 86_400;
    let cache = match cache {
        Some(CacheOption::NoStore) => quote!(::router_auy::contract::CachePlan::NO_STORE),
        Some(CacheOption::Public(seconds, version)) => {
            let value = seconds
                .base10_parse::<u64>()
                .unwrap_or(MAX_SHORT_CACHE_SECS + 1);
            if value > MAX_SHORT_CACHE_SECS {
                return quote!(compile_error!(
                    "cache acima de 1 dia exige CachePlan::versioned(..., AssetVersion); a macro só aceita prazo curto"
                ));
            }
            quote!(
                ::router_auy::contract::CachePlan::public(
                    ::core::time::Duration::from_secs(#seconds),
                    #version,
                )
            )
        }
        None if public_cache => quote!(::router_auy::contract::CachePlan::public(
            ::core::time::Duration::from_secs(60),
            "v1",
        )),
        Some(CacheOption::Private) | None => {
            quote!(::router_auy::contract::CachePlan::PRIVATE)
        }
    };
    match last_modified {
        Some(seconds) => quote!(#cache.with_last_modified(#seconds)),
        None => cache,
    }
}

fn origins_policy(
    origins: Option<Vec<LitStr>>,
    cors_credentials: Option<LitBool>,
    cors_expose: Option<Vec<LitStr>>,
    cors_allow_headers: Option<Vec<LitStr>>,
) -> TokenStream2 {
    let origins = origins.filter(|origins| !origins.is_empty()).map_or_else(
        || quote!(::router_auy::contract::OriginPolicy::SAME_ORIGIN),
        |origins| quote!(::router_auy::contract::OriginPolicy::new(&[#(#origins),*])),
    );
    let origins = if cors_credentials.is_some_and(|value| value.value) {
        quote!(#origins.with_credentials())
    } else {
        origins
    };
    let origins = match cors_expose {
        Some(headers) => quote!(#origins.with_readable_headers(&[#(#headers),*])),
        None => origins,
    };
    match cors_allow_headers {
        Some(headers) => quote!(#origins.with_allowed_headers(&[#(#headers),*])),
        None => origins,
    }
}

fn csrf_policy(csrf: Option<CsrfOption>) -> TokenStream2 {
    match csrf {
        None => quote!(::router_auy::contract::CsrfRoute::Inherit),
        Some(CsrfOption::Exempt(reason)) => {
            quote!(::router_auy::contract::CsrfRoute::Exempt(#reason))
        }
        Some(CsrfOption::Capability(reason)) => {
            quote!(::router_auy::contract::CsrfRoute::Capability(#reason))
        }
        Some(CsrfOption::Stateless(reason)) => {
            quote!(::router_auy::contract::CsrfRoute::Stateless(#reason))
        }
    }
}

fn referrer_policy_policy(policy: Option<ReferrerPolicyOption>) -> TokenStream2 {
    let ident = format_ident!(
        "{}",
        policy
            .unwrap_or(ReferrerPolicyOption::StrictOriginWhenCrossOrigin)
            .ident()
    );
    quote!(::router_auy::contract::ReferrerPolicy::#ident)
}

fn corp_policy(corp: Option<CorpOption>) -> TokenStream2 {
    corp.map_or_else(
        || quote!(::core::option::Option::None),
        |corp| {
            let ident = format_ident!("{}", corp.ident());
            quote!(::core::option::Option::Some(
                ::router_auy::contract::CrossOriginResourcePolicy::#ident
            ))
        },
    )
}

fn limits_policy(
    budget: Option<BudgetOption>,
    timeout: Option<Expr>,
) -> (TokenStream2, TokenStream2) {
    let budget = budget.map_or_else(
        || quote!(::router_auy::contract::Budget::DEFAULT),
        |BudgetOption {
             body_bytes,
             max_events,
             max_concurrent,
         }| {
            quote!(::router_auy::contract::Budget {
                body_bytes: #body_bytes,
                max_events: #max_events,
                max_concurrent: #max_concurrent,
            })
        },
    );
    let timeout = timeout.map_or_else(
        || quote!(::core::option::Option::None),
        |seconds| {
            quote!(::core::option::Option::Some(
                ::core::time::Duration::from_secs(#seconds)
            ))
        },
    );
    (budget, timeout)
}

fn flags_policy(
    handler_cache: Option<LitBool>,
    head_static: Option<LitBool>,
    indexable: Option<LitBool>,
) -> (TokenStream2, TokenStream2, TokenStream2) {
    (
        handler_cache.map_or_else(|| quote!(false), |value| quote!(#value)),
        head_static.map_or_else(|| quote!(false), |value| quote!(#value)),
        indexable.map_or_else(|| quote!(false), |value| quote!(#value)),
    )
}

fn response_policy(
    content_type: Option<LitStr>,
    cookie: Option<LitStr>,
    cookies: Option<Vec<CookieOption>>,
    form_method: Option<FormMethodOption>,
    csp: Option<CspOption>,
) -> (
    TokenStream2,
    TokenStream2,
    TokenStream2,
    TokenStream2,
    TokenStream2,
) {
    let content_type =
        content_type.map_or_else(|| quote!("application/json"), |value| quote!(#value));
    let cookie = cookie.map_or_else(
        || quote!(::router_auy::contract::CookiePolicy::NONE),
        |name| quote!(::router_auy::contract::CookiePolicy::session(#name)),
    );
    let cookies = cookies.map_or_else(Vec::new, |items| {
        items
            .into_iter()
            .map(|item| match item {
                CookieOption::Session(name) => {
                    quote!(::router_auy::contract::CookiePolicy::session(#name))
                }
                CookieOption::Transient(name, seconds) => {
                    quote!(::router_auy::contract::CookiePolicy::transient(#name, ::core::time::Duration::from_secs(#seconds)))
                }
            })
            .collect()
    });
    let cookies = quote!(&[#(#cookies),*]);
    let form_method = form_method.map_or_else(
        || quote!(::router_auy::contract::FormMethod::IGNORE),
        |option| {
            let ident = format_ident!("{}", option.ident());
            quote!(::router_auy::contract::FormMethod::#ident)
        },
    );
    let csp = match csp {
        None | Some(CspOption::Strict) => quote!(::router_auy::contract::Csp::STRICT),
        Some(CspOption::Static) => quote!(::router_auy::contract::Csp::STATIC),
        Some(CspOption::Inline) => quote!(::router_auy::contract::Csp::INLINE),
        Some(CspOption::Custom(expression)) => quote!(#expression),
    };
    (content_type, cookie, cookies, form_method, csp)
}

pub(super) fn policy_tokens(method: &str, options: PolicyOptions) -> PolicyTokens {
    let PolicyOptions {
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
    } = options;
    let AccessPolicy {
        auth,
        effect,
        public_cache,
    } = access_policy(method, auth, effect);
    let cache = cache_policy(cache, last_modified, public_cache);
    let origins = origins_policy(origins, cors_credentials, cors_expose, cors_allow_headers);
    let csrf = csrf_policy(csrf);
    let referrer_policy = referrer_policy_policy(referrer_policy);
    let corp = corp_policy(corp);
    let (budget, timeout) = limits_policy(budget, timeout);
    let (vary, preload) = (
        vary.map_or_else(|| quote!(&[]), |values| quote!(&[#(#values),*])),
        preload.map_or_else(|| quote!(&[]), |values| quote!(&[#(#values),*])),
    );
    let (handler_cache, head_static, indexable) =
        flags_policy(handler_cache, head_static, indexable);
    let (content_type, cookie, cookies, form_method, csp) =
        response_policy(content_type, cookie, cookies, form_method, csp);

    PolicyTokens {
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
    }
}
