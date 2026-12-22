//! Parsers das anotações e do macro funcional `scope!`.

mod args;
mod options;
mod parsers;

#[cfg(test)]
mod tests;

pub(crate) use self::options::{APP_OPTIONS, ROUTE_OPTIONS};

pub(crate) use self::options::{
    AppArgs, AuthOption, BudgetOption, CacheOption, CookieOption, CorpOption, CspOption,
    CsrfOption, EffectOption, FormMethodOption, NoArgs, ReferrerPolicyOption, RouteArgs, ScopeArgs,
};

pub(crate) const METHODS: &[&str] = &[
    "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "TRACE", "CONNECT",
];
