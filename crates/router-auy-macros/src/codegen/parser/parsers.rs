//! Analisadores das opções aditivas de `#[route]`.

use syn::parse::ParseStream;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Error, Expr, ExprCall, LitStr, Member, Path, Result, Token, bracketed};

use super::options::{
    AuthOption, BudgetOption, CacheOption, CookieOption, CorpOption, CspOption, CsrfOption,
    EffectOption, FormMethodOption, ReferrerPolicyOption,
};

pub(super) fn parse_eq(input: ParseStream<'_>) -> Result<()> {
    input.parse::<Token![=]>()?;
    Ok(())
}

pub(super) fn parse_handler(input: ParseStream<'_>) -> Result<Path> {
    input.parse()
}

pub(super) fn parse_path_list(input: ParseStream<'_>) -> Result<Vec<Path>> {
    let list;
    bracketed!(list in input);
    Ok(Punctuated::<Path, Token![,]>::parse_terminated(&list)?
        .into_iter()
        .collect())
}

pub(super) fn parse_auth(input: ParseStream<'_>) -> Result<AuthOption> {
    let name = ident_name(&input.parse()?)?.to_ascii_lowercase();
    match name.as_str() {
        "public" => Ok(AuthOption::Public),
        "authenticated" => Ok(AuthOption::Authenticated),
        _ => Err(Error::new(
            input.span(),
            "auth inválido; use `public` ou `authenticated`",
        )),
    }
}

pub(super) fn parse_effect(input: ParseStream<'_>) -> Result<EffectOption> {
    let name = ident_name(&input.parse()?)?
        .to_ascii_lowercase()
        .replace('_', "");
    match name.as_str() {
        "readonly" => Ok(EffectOption::ReadOnly),
        "mutating" => Ok(EffectOption::Mutating),
        "consequential" => Ok(EffectOption::Consequential),
        _ => Err(Error::new(
            input.span(),
            "effect inválido; use `read_only`, `mutating` ou `consequential`",
        )),
    }
}

pub(super) fn parse_cache(input: ParseStream<'_>) -> Result<CacheOption> {
    let expression: Expr = input.parse()?;
    match &expression {
        Expr::Path(path) => match path
            .path
            .get_ident()
            .map(ToString::to_string)
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "private" => Ok(CacheOption::Private),
            "no_store" => Ok(CacheOption::NoStore),
            _ => Err(Error::new(
                expression.span(),
                "cache inválido; use `private`, `no_store` ou `public(segundos, \"versão\")`",
            )),
        },
        Expr::Call(ExprCall { func, args, .. }) => {
            let name = ident_name(func)?.to_ascii_lowercase();
            if name != "public" || args.len() != 2 {
                return Err(Error::new(
                    expression.span(),
                    "cache inválido; use `public(segundos, \"versão\")`",
                ));
            }
            let seconds = args
                .first()
                .ok_or_else(|| Error::new(expression.span(), "segundos ausentes"))?;
            let Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Int(seconds),
                ..
            }) = seconds
            else {
                return Err(Error::new(
                    seconds.span(),
                    "os segundos do cache devem ser um literal inteiro",
                ));
            };
            let version = args
                .last()
                .ok_or_else(|| Error::new(expression.span(), "versão ausente"))?;
            let Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(version),
                ..
            }) = version
            else {
                return Err(Error::new(
                    version.span(),
                    "a versão do cache deve ser um literal string",
                ));
            };
            Ok(CacheOption::Public(seconds.clone(), version.clone()))
        }
        _ => Err(Error::new(
            expression.span(),
            "cache inválido; use `private`, `no_store` ou `public(segundos, \"versão\")`",
        )),
    }
}

pub(super) fn parse_origins(input: ParseStream<'_>) -> Result<Vec<LitStr>> {
    parse_str_list(input)
}

pub(super) fn parse_str_list(input: ParseStream<'_>) -> Result<Vec<LitStr>> {
    let expression: Expr = input.parse()?;
    let Expr::Array(array) = &expression else {
        return Err(Error::new(
            expression.span(),
            "esperada uma lista de literais string",
        ));
    };
    array
        .elems
        .iter()
        .map(|element| match element {
            Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(value),
                ..
            }) => Ok(value.clone()),
            _ => Err(Error::new(
                element.span(),
                "a lista aceita apenas literais string",
            )),
        })
        .collect()
}

pub(super) fn parse_cookie(input: ParseStream<'_>) -> Result<LitStr> {
    let expression: Expr = input.parse()?;
    let Expr::Call(ExprCall { func, args, .. }) = &expression else {
        return Err(Error::new(
            expression.span(),
            "cookie inválido; use `cookie = session(\"__Host-name\")`",
        ));
    };
    if !ident_name(func)?.eq_ignore_ascii_case("session") || args.len() != 1 {
        return Err(Error::new(
            expression.span(),
            "cookie inválido; use `cookie = session(\"__Host-name\")`",
        ));
    }
    match args.first() {
        Some(Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(name),
            ..
        })) => Ok(name.clone()),
        _ => Err(Error::new(
            expression.span(),
            "cookie exige um nome literal string",
        )),
    }
}

pub(super) fn parse_cookies(input: ParseStream<'_>) -> Result<Vec<CookieOption>> {
    let list;
    bracketed!(list in input);
    let expressions = Punctuated::<Expr, Token![,]>::parse_terminated(&list)?;
    let mut cookies = Vec::new();
    for expression in expressions {
        let Expr::Call(ExprCall { func, args, .. }) = &expression else {
            return Err(Error::new(
                expression.span(),
                "cookies inválido; use `[session(\"__Host-name\"), transient(\"__Host-name\", segundos)]`",
            ));
        };
        let name = ident_name(func)?.to_ascii_lowercase();
        match name.as_str() {
            "session" if args.len() == 1 => match args.first() {
                Some(Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(cookie),
                    ..
                })) => cookies.push(CookieOption::Session(cookie.clone())),
                _ => {
                    return Err(Error::new(
                        expression.span(),
                        "cookie exige um nome literal string",
                    ));
                }
            },
            "transient" if args.len() == 2 => {
                let name = match args.first() {
                    Some(Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Str(cookie),
                        ..
                    })) => cookie.clone(),
                    _ => {
                        return Err(Error::new(
                            expression.span(),
                            "cookie exige um nome literal string",
                        ));
                    }
                };
                let seconds = match args.last() {
                    Some(Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Int(seconds),
                        ..
                    })) => seconds.base10_parse::<u64>()?,
                    _ => {
                        return Err(Error::new(
                            expression.span(),
                            "cookie transitório exige prazo em segundos",
                        ));
                    }
                };
                if seconds == 0 {
                    return Err(Error::new(
                        expression.span(),
                        "cookie transitório exige prazo positivo",
                    ));
                }
                cookies.push(CookieOption::Transient(name, seconds));
            }
            _ => {
                return Err(Error::new(
                    expression.span(),
                    "cookies inválido; use `session(\"__Host-name\")` ou `transient(\"__Host-name\", segundos)`",
                ));
            }
        }
    }
    if cookies.is_empty() {
        return Err(Error::new(
            input.span(),
            "cookies exige ao menos um cookie declarado",
        ));
    }
    Ok(cookies)
}

pub(super) fn parse_form_method(input: ParseStream<'_>) -> Result<FormMethodOption> {
    let expression: Expr = input.parse()?;
    let name = ident_name(&expression)?
        .to_ascii_lowercase()
        .replace('_', "");
    match name.as_str() {
        "ignore" => Ok(FormMethodOption::Ignore),
        "put" => Ok(FormMethodOption::Put),
        "putpatch" => Ok(FormMethodOption::PutPatch),
        "putpatchdelete" => Ok(FormMethodOption::PutPatchDelete),
        _ => Err(Error::new(
            expression.span(),
            "form_method inválido; use `ignore`, `put`, `put_patch` ou `put_patch_delete`",
        )),
    }
}

pub(super) fn parse_csp(input: ParseStream<'_>) -> Result<CspOption> {
    let expression: Expr = input.parse()?;
    let name = match &expression {
        Expr::Path(path) => path.path.segments.last().map(|segment| {
            segment
                .ident
                .to_string()
                .to_ascii_lowercase()
                .replace('_', "")
        }),
        _ => None,
    };
    match name.as_deref() {
        Some("strict") => Ok(CspOption::Strict),
        Some("sameorigin") => Ok(CspOption::Static),
        Some("inline") => Ok(CspOption::Inline),
        _ => Ok(CspOption::Custom(Box::new(expression))),
    }
}

pub(super) fn parse_csrf(input: ParseStream<'_>) -> Result<CsrfOption> {
    let expression: Expr = input.parse()?;
    let Expr::Call(ExprCall { func, args, .. }) = &expression else {
        return Err(Error::new(
            expression.span(),
            "csrf inválido; use `exempt(\"motivo\")`, `capability(\"motivo\")` ou `stateless(\"motivo\")`",
        ));
    };
    let name = ident_name(func)?.to_ascii_lowercase();
    let reason = match args.first() {
        Some(Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(reason),
            ..
        })) if args.len() == 1 => reason.clone(),
        _ => {
            return Err(Error::new(
                expression.span(),
                "csrf exige um motivo literal string",
            ));
        }
    };
    match name.as_str() {
        "exempt" => Ok(CsrfOption::Exempt(reason)),
        "capability" => Ok(CsrfOption::Capability(reason)),
        "stateless" => Ok(CsrfOption::Stateless(reason)),
        _ => Err(Error::new(
            expression.span(),
            "csrf inválido; use `exempt(\"motivo\")`, `capability(\"motivo\")` ou `stateless(\"motivo\")`",
        )),
    }
}

pub(super) fn parse_referrer_policy(input: ParseStream<'_>) -> Result<ReferrerPolicyOption> {
    let expression: Expr = input.parse()?;
    let name = ident_name(&expression)?
        .to_ascii_lowercase()
        .replace('_', "");
    match name.as_str() {
        "strictoriginwhencrossorigin" => Ok(ReferrerPolicyOption::StrictOriginWhenCrossOrigin),
        "noreferrer" => Ok(ReferrerPolicyOption::NoReferrer),
        "sameorigin" => Ok(ReferrerPolicyOption::SameOrigin),
        _ => Err(Error::new(
            expression.span(),
            "referrer_policy inválido; use `strict_origin_when_cross_origin`, `no_referrer` ou `same_origin`",
        )),
    }
}

pub(super) fn parse_corp(input: ParseStream<'_>) -> Result<CorpOption> {
    let expression: Expr = input.parse()?;
    let name = ident_name(&expression)?
        .to_ascii_lowercase()
        .replace('_', "");
    match name.as_str() {
        "sameorigin" => Ok(CorpOption::SameOrigin),
        "samesite" => Ok(CorpOption::SameSite),
        "crossorigin" => Ok(CorpOption::CrossOrigin),
        _ => Err(Error::new(
            expression.span(),
            "corp inválido; use `same_origin`, `same_site` ou `cross_origin`",
        )),
    }
}

pub(super) fn parse_budget(input: ParseStream<'_>) -> Result<BudgetOption> {
    let expression: Expr = input.parse()?;
    let values: Vec<Expr> = match &expression {
        Expr::Tuple(tuple) => tuple.elems.iter().cloned().collect(),
        Expr::Array(array) => array.elems.iter().cloned().collect(),
        Expr::Call(ExprCall { args, .. }) => args.iter().cloned().collect(),
        Expr::Struct(structure) => {
            let mut named: Vec<(String, Expr)> = Vec::new();
            for field in &structure.fields {
                let name = match &field.member {
                    Member::Named(ident) => ident.to_string(),
                    Member::Unnamed(index) => index.index.to_string(),
                };
                named.push((name, field.expr.clone()));
            }
            let pick = |key: &str| -> Result<Expr> {
                named
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value.clone())
                    .ok_or_else(|| Error::new(expression.span(), format!("budget falta `{key}`")))
            };
            return Ok(BudgetOption {
                body_bytes: pick("body_bytes")?,
                max_events: pick("max_events")?,
                max_concurrent: pick("max_concurrent")?,
            });
        }
        _ => {
            return Err(Error::new(
                expression.span(),
                "budget inválido; use `(bytes, eventos, concorrência)`",
            ));
        }
    };
    let [body_bytes, max_events, max_concurrent] = values.as_slice() else {
        return Err(Error::new(
            expression.span(),
            "budget exige três valores: bytes, eventos, concorrência",
        ));
    };
    Ok(BudgetOption {
        body_bytes: body_bytes.clone(),
        max_events: max_events.clone(),
        max_concurrent: max_concurrent.clone(),
    })
}

fn ident_name(expression: &Expr) -> Result<String> {
    match expression {
        Expr::Path(path) => path
            .path
            .get_ident()
            .map(ToString::to_string)
            .ok_or_else(|| Error::new(expression.span(), "esperado um identificador")),
        Expr::Group(group) => ident_name(&group.expr),
        _ => Err(Error::new(expression.span(), "esperado um identificador")),
    }
}
