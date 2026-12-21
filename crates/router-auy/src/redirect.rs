//! Redirecionamentos tipados: `Location` sempre derivado do `RouteSpec`.
//!
//! Nenhum redirecionamento aceita string livre. O destino é a mesma URI reversa
//! de [`crate::link::link`], validada como caminho interno, e o código é um
//! conjunto fechado com a semântica de método declarada.

use crate::contract::EmptyBody;
use commons_auy::auy_trace_result;
use http::{HeaderValue, Response, StatusCode, Uri, header};

use crate::contract::{PathParams, Project, RouteSpec};
use crate::error::RouteError;
use crate::link;

/// Código do redirecionamento e o que ele promete ao método.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RedirectKind {
    /// `303 See Other`: o cliente segue com `GET` (pós-mutação de formulário).
    SeeOther,
    /// `307 Temporary Redirect`: método e corpo preservados.
    Temporary,
    /// `308 Permanent Redirect`: método e corpo preservados.
    Permanent,
}

impl RedirectKind {
    /// Status HTTP do redirecionamento.
    #[must_use]
    pub const fn status(self) -> StatusCode {
        match self {
            Self::SeeOther => StatusCode::SEE_OTHER,
            Self::Temporary => StatusCode::TEMPORARY_REDIRECT,
            Self::Permanent => StatusCode::PERMANENT_REDIRECT,
        }
    }
}

/// Resposta de redirecionamento pronta, com `Location` interno.
#[derive(Clone, Debug)]
pub struct Redirect {
    kind: RedirectKind,
    location: Uri,
}

impl Redirect {
    /// `303` para a operação `R`.
    pub fn see_other<R: RouteSpec>(params: &R::Params) -> Result<Self, RouteError> {
        auy_trace_result!(public, "route", "route.redirect.see_other", {
            Self::new(RedirectKind::SeeOther, params)
        })
    }

    /// `307` para a operação `R`.
    pub fn temporary<R: RouteSpec>(params: &R::Params) -> Result<Self, RouteError> {
        auy_trace_result!(public, "route", "route.redirect.temporary", {
            Self::new(RedirectKind::Temporary, params)
        })
    }

    /// `308` para a operação `R`.
    pub fn permanent<R: RouteSpec>(params: &R::Params) -> Result<Self, RouteError> {
        auy_trace_result!(public, "route", "route.redirect.permanent", {
            Self::new(RedirectKind::Permanent, params)
        })
    }

    fn new<P: PathParams>(kind: RedirectKind, params: &P) -> Result<Self, RouteError> {
        auy_trace_result!(internal, "route", "route.redirect.new", {
            Self::try_new(kind, params)
        })
    }

    fn try_new<P: PathParams>(kind: RedirectKind, params: &P) -> Result<Self, RouteError> {
        let location = to_uri(params)?;
        Ok(Self { kind, location })
    }

    /// Código usado.
    #[must_use]
    pub const fn kind(&self) -> RedirectKind {
        self.kind
    }

    /// Destino validado.
    #[must_use]
    pub const fn location(&self) -> &Uri {
        &self.location
    }
}

/// URI interna validada para `Location`.
fn to_uri<P: PathParams>(params: &P) -> Result<Uri, RouteError> {
    auy_trace_result!(internal, "route", "route.redirect.to_uri", {
        to_uri_inner(params)
    })
}

fn to_uri_inner<P: PathParams>(params: &P) -> Result<Uri, RouteError> {
    let location = params.to_uri();
    let path = location.path();
    let valid = location.scheme().is_none()
        && location.authority().is_none()
        && path.starts_with('/')
        && !path.starts_with("//")
        && !path.contains('\\')
        && !path.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
        && !path.split('/').any(|segment| matches!(segment, "." | ".."));
    if !valid {
        return Err(RouteError::InvalidRequest {
            reason: "Location de redirecionamento precisa ser caminho interno",
        });
    }
    Ok(location)
}

impl Project for Redirect {
    type Body = EmptyBody;

    fn project(self) -> Response<EmptyBody> {
        let mut response = Response::new(EmptyBody);
        *response.status_mut() = self.kind.status();
        if let Ok(value) = HeaderValue::from_str(&self.location.to_string()) {
            response.headers_mut().insert(header::LOCATION, value);
        }
        response
    }
}

/// URL canônica absoluta da operação: origem declarada + URI reversa.
///
/// A origem vem do manifesto (`Routes::with_canonical_origin`), nunca do request.
///
/// # Errors
///
/// Devolve [`RouteError::InvalidRequest`] quando a origem não é `http(s)://host`
/// sem path ou quando a URI reversa não é interna.
pub fn canonical<R: RouteSpec>(origin: &str, params: &R::Params) -> Result<Uri, RouteError> {
    auy_trace_result!(public, "route", "route.redirect.canonical", {
        canonical_inner::<R>(origin, params)
    })
}

fn canonical_inner<R: RouteSpec>(origin: &str, params: &R::Params) -> Result<Uri, RouteError> {
    let origin = origin.trim_end_matches('/');
    if !(origin.starts_with("https://") || origin.starts_with("http://"))
        || origin.contains(['?', '#'])
        || origin
            .split_once("://")
            .is_none_or(|(_, rest)| rest.is_empty() || rest.contains('/'))
    {
        return Err(RouteError::InvalidRequest {
            reason: "origem canônica inválida",
        });
    }
    let path = link::link::<R>(params)?;
    let text = format!("{origin}{path}");
    text.parse::<Uri>().map_err(|_| RouteError::InvalidRequest {
        reason: "URL canônica inválida",
    })
}

#[cfg(test)]
mod tests {
    use http::Method;
    use serde::Deserialize;

    use super::*;
    use crate::contract::{AuthRequirement, EffectClass, OperationId, sealed::Sealed};

    #[derive(Deserialize)]
    struct Params(String);

    impl PathParams for Params {
        const PATH: &'static str = "/orders/{id}";

        fn to_uri(&self) -> Uri {
            self.0.parse().expect("uri")
        }
    }

    impl Sealed for Params {}

    struct ShowOrder;

    impl Sealed for ShowOrder {}

    impl RouteSpec for ShowOrder {
        const OP: OperationId = OperationId::from_static("show_order");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        type Params = Params;
        type Body = ();
        type Query = ();
        type Output = Response<EmptyBody>;
    }

    #[test]
    fn redirect_uses_typed_location() {
        let redirect =
            Redirect::see_other::<ShowOrder>(&Params("/orders/42".to_owned())).expect("redirect");
        assert_eq!(redirect.kind().status(), StatusCode::SEE_OTHER);
        let response = redirect.project();
        assert_eq!(response.headers()[header::LOCATION], "/orders/42");
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
    }

    #[test]
    fn redirect_rejects_free_url() {
        for location in [
            "https://evil.example/",
            "//evil.example/x",
            "javascript:alert(1)",
        ] {
            assert!(
                Redirect::permanent::<ShowOrder>(&Params(location.to_owned())).is_err(),
                "{location}"
            );
        }
    }

    #[test]
    fn canonical_is_absolute_and_declared() {
        let uri = canonical::<ShowOrder>("https://example.com", &Params("/orders/42".to_owned()))
            .expect("canonical");
        assert_eq!(uri.to_string(), "https://example.com/orders/42");
        assert!(
            canonical::<ShowOrder>("https://example.com/x", &Params("/orders/42".to_owned()))
                .is_err()
        );
        assert!(
            canonical::<ShowOrder>("ftp://example.com", &Params("/orders/42".to_owned())).is_err()
        );
    }
}
