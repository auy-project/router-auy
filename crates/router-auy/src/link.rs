//! Link interno: a mesma testemunha do match, sem segundo compilador de path.

use commons_auy::auy_trace_result;
use http::Uri;

use crate::contract::{PathParams, RouteSpec};
use crate::error::RouteError;

/// URI reversa da operação.
///
/// A URI reversa vem de `PathParams::to_uri`; nenhuma interpolação manual é aceita.
/// O resultado é validado: só caminho absoluto interno, nunca URL absoluta,
/// `javascript:`, `data:` ou travessia.
///
/// # Errors
///
/// Devolve [`RouteError::InvalidParams`] quando o URI não é um caminho interno.
pub fn link<R: RouteSpec>(params: &R::Params) -> Result<Uri, RouteError> {
    auy_trace_result!(public, "route", "route.link", {
        let uri = params.to_uri();
        let path = uri.path();
        let valid = uri.scheme().is_none()
            && uri.authority().is_none()
            && path.starts_with('/')
            && !path.starts_with("//")
            && !path.contains('\\')
            && !path.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
            && !path.split('/').any(|segment| matches!(segment, "." | ".."));
        if valid {
            Ok(uri)
        } else {
            Err(RouteError::InvalidParams {
                op: R::OP,
                field: "path",
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use http::Method;
    use serde::Deserialize;

    use super::*;
    use crate::contract::{
        AuthRequirement, EffectClass, OperationId, PathParams, RouteSpec, sealed::Sealed,
    };

    #[derive(Deserialize)]
    struct Params(String);

    impl PathParams for Params {
        const PATH: &'static str = "/items/{id}";

        fn to_uri(&self) -> Uri {
            self.0.parse().expect("uri")
        }
    }

    impl Sealed for Params {}

    struct Spec;

    impl Sealed for Spec {}

    impl RouteSpec for Spec {
        const OP: OperationId = OperationId::from_static("show_item");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        type Params = Params;
        type Body = ();
        type Query = ();
        type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
    }

    #[test]
    fn link_internal_path_is_accepted() {
        assert_eq!(
            link::<Spec>(&Params("/items/1?tab=2".to_owned()))
                .expect("link")
                .to_string(),
            "/items/1?tab=2"
        );
    }

    #[test]
    fn link_rejects_absolute_url() {
        assert!(link::<Spec>(&Params("https://evil.example/".to_owned())).is_err());
    }

    #[test]
    fn link_rejects_javascript_scheme() {
        assert!(link::<Spec>(&Params("javascript:alert(1)".to_owned())).is_err());
    }

    #[test]
    fn link_rejects_traversal() {
        assert!(link::<Spec>(&Params("/items/../admin".to_owned())).is_err());
        assert!(link::<Spec>(&Params("//evil.example/x".to_owned())).is_err());
    }
}
