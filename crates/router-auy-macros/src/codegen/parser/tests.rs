use super::{METHODS, ROUTE_OPTIONS};
use crate::codegen::path::handler_name;

#[test]
fn options_are_listed_for_diagnostics() {
    for option in [
        "handler",
        "middleware",
        "auth",
        "effect",
        "cache",
        "origins",
        "budget",
        "timeout",
        "body",
        "query",
        "body_decoder",
        "last_modified",
        "handler_cache",
        "head_static",
        "content_type",
        "vary",
        "cookie",
        "cookies",
        "form_method",
        "preload",
        "indexable",
        "cors_credentials",
        "cors_expose",
        "cors_allow_headers",
        "csrf",
        "referrer_policy",
        "corp",
        "csp",
    ] {
        assert!(
            ROUTE_OPTIONS.contains(option),
            "`{option}` ausente na mensagem de erro"
        );
    }
    assert!(ROUTE_OPTIONS.contains("strict|same_origin|inline|CAMINHO"));
    assert_eq!(METHODS.first(), Some(&"GET"));
    assert_eq!(handler_name("site.search"), "search");
}

#[test]
fn parses_route_arguments_and_default_handler() {
    let parsed = syn::parse_str::<super::RouteArgs>(
        "GET, \"/entry/:id\", \"site.createEntry\", auth = public",
    );
    assert!(parsed.is_ok());
    let Ok(parsed) = parsed else {
        return;
    };
    assert_eq!(parsed.method, "GET");
    assert_eq!(parsed.path.value(), "/entry/:id");
    assert!(parsed.handler.is_ident("create_entry"));
    assert!(matches!(parsed.auth, Some(super::AuthOption::Public)));
}

#[test]
fn parses_declared_input_and_output_types() {
    let Ok(parsed) = syn::parse_str::<super::RouteArgs>(
        "POST, \"/items\", \"items.create\", body = CreateBody, query = Filter, output = ItemView",
    ) else {
        return;
    };
    assert_eq!(
        parsed
            .body
            .map(|body| quote::ToTokens::to_token_stream(&body).to_string()),
        Some("CreateBody".to_owned())
    );
    assert_eq!(
        parsed
            .query
            .map(|query| quote::ToTokens::to_token_stream(&query).to_string()),
        Some("Filter".to_owned())
    );
    assert_eq!(
        parsed
            .output
            .map(|output| quote::ToTokens::to_token_stream(&output).to_string()),
        Some("ItemView".to_owned())
    );
}
#[test]
fn parses_extra_cookies_with_transient_bounds() {
    let Ok(parsed) = syn::parse_str::<super::RouteArgs>(
        "GET, \"/login\", \"site.login\", cookies = [session(\"__Host-session\"), transient(\"__Host-state\", 600)]",
    ) else {
        panic!("lista de cookies deve ser aceita");
    };
    let cookies = parsed.cookies.expect("cookies");
    assert_eq!(cookies.len(), 2);
    assert!(matches!(cookies[0], super::CookieOption::Session(_)));
    assert!(matches!(cookies[1], super::CookieOption::Transient(_, 600)));
    assert!(
        syn::parse_str::<super::RouteArgs>(
            "GET, \"/login\", \"site.login\", cookies = [transient(\"__Host-state\", 0)]"
        )
        .is_err()
    );
}

#[test]
fn parses_response_policy_options() {
    let Ok(parsed) = syn::parse_str::<super::RouteArgs>(
        "GET, \"/home\", \"site.home\", handler = home, auth = public, \
         last_modified = 1_700_000_000, handler_cache = true, head_static = false, \
         content_type = \"text/html; charset=utf-8\", vary = [\"accept-encoding\"], \
         cookie = session(\"__Host-session\"), form_method = put_patch_delete, \
         preload = [\"/V2/assets/css/portal/portal-base.css\"], indexable = true, \
         cors_credentials = true, cors_expose = [\"x-request-id\"], \
         cors_allow_headers = [\"content-type\", \"x-upload-token\"], \
         csrf = capability(\"upload assinado\"), referrer_policy = no_referrer, \
         corp = cross_origin, csp = same_origin",
    ) else {
        panic!("opções de política devem ser aceitas");
    };
    assert_eq!(
        parsed
            .last_modified
            .map(|value| value.base10_parse::<u64>().expect("inteiro")),
        Some(1_700_000_000)
    );
    assert!(parsed.handler_cache.expect("handler_cache").value);
    assert!(!parsed.head_static.expect("head_static").value);
    assert_eq!(
        parsed.content_type.expect("content_type").value(),
        "text/html; charset=utf-8"
    );
    assert_eq!(parsed.vary.expect("vary")[0].value(), "accept-encoding");
    assert_eq!(parsed.cookie.expect("cookie").value(), "__Host-session");
    assert!(matches!(
        parsed.form_method.expect("form_method"),
        super::FormMethodOption::PutPatchDelete
    ));
    assert_eq!(
        parsed.preload.expect("preload")[0].value(),
        "/V2/assets/css/portal/portal-base.css"
    );
    assert!(parsed.indexable.expect("indexable").value);
    assert!(parsed.cors_credentials.expect("cors_credentials").value);
    assert_eq!(
        parsed.cors_expose.expect("cors_expose")[0].value(),
        "x-request-id"
    );
    let allowed = parsed.cors_allow_headers.expect("cors_allow_headers");
    assert_eq!(allowed[0].value(), "content-type");
    assert_eq!(allowed[1].value(), "x-upload-token");
    assert!(matches!(
        parsed.csrf,
        Some(super::CsrfOption::Capability(reason)) if reason.value() == "upload assinado"
    ));
    assert!(matches!(
        parsed.referrer_policy,
        Some(super::ReferrerPolicyOption::NoReferrer)
    ));
    assert!(matches!(parsed.corp, Some(super::CorpOption::CrossOrigin)));
    assert!(matches!(parsed.csp.expect("csp"), super::CspOption::Static));
}

#[test]
fn parses_stateless_csrf_option() {
    let parsed = syn::parse_str::<super::RouteArgs>(
        "POST, \"/uploads\", \"uploads.create\", csrf = stateless(\"ticket anônimo\")",
    )
    .expect("csrf stateless deve ser aceito");
    assert!(matches!(
        parsed.csrf,
        Some(super::CsrfOption::Stateless(reason)) if reason.value() == "ticket anônimo"
    ));
}

#[test]
fn parses_inline_csp_option() {
    let parsed = syn::parse_str::<super::RouteArgs>("GET, \"/lab\", \"lab.csp\", csp = inline")
        .expect("csp inline deve ser aceito");
    assert!(matches!(parsed.csp.expect("csp"), super::CspOption::Inline));
}

#[test]
fn rejects_invalid_response_policy_options() {
    for argument in [
        "handler_cache = yes",
        "last_modified = 1.5",
        "content_type = 7",
        "vary = accept-encoding",
        "cookie = \"__Host-session\"",
        "form_method = delete",
        "preload = [\"/a\", 2]",
        "indexable = 1",
        "cors_credentials = 1",
        "cors_expose = x-request-id",
        "cors_allow_headers = x-upload-token",
        "csrf = exempt(1)",
        "csrf = other(\"motivo\")",
        "referrer_policy = unsafe_url",
        "corp = anywhere",
    ] {
        let attribute = format!("GET, \"/x\", \"x.y\", {argument}");
        assert!(
            syn::parse_str::<super::RouteArgs>(&attribute).is_err(),
            "{attribute}"
        );
    }
}

#[test]
fn accepts_custom_csp_path() {
    let parsed = syn::parse_str::<super::RouteArgs>("GET, \"/x\", \"x.y\", csp = PORTAL_CSP")
        .expect("caminho de CSP deve ser aceito");
    assert!(matches!(parsed.csp, Some(super::CspOption::Custom(_))));
}
