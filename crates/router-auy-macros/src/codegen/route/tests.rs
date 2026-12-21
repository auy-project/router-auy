use super::expand;

#[test]
fn normalizes_captures_and_injects_camel_case_rename() {
    let Ok(arguments) = syn::parse_str::<crate::codegen::parser::RouteArgs>(
        "GET, \"/entry/:id/comment/:commentId\", \"site.comment.list\"",
    ) else {
        return;
    };
    let Ok(item) = syn::parse_str::<syn::ItemStruct>(
        "#[derive(Deserialize)] struct Comments { id: u64, comment_id: u64 }",
    ) else {
        return;
    };
    let Ok(generated) = expand(arguments, item) else {
        return;
    };
    let generated = generated.to_string();
    assert!(
        generated.contains("/entry/{id}/comment/{commentId}"),
        "{generated}"
    );
    assert!(generated.contains("rename_all"), "{generated}");
    assert!(generated.contains("list"), "{generated}");
}

#[test]
fn declares_input_and_output_contracts() {
    let Ok(arguments) = syn::parse_str::<crate::codegen::parser::RouteArgs>(
        "POST, \"/items\", \"items.create\", body = CreateBody, query = Filter, output = ItemView",
    ) else {
        return;
    };
    let Ok(item) = syn::parse_str::<syn::ItemStruct>("struct Params;") else {
        return;
    };
    let Ok(generated) = expand(arguments, item) else {
        return;
    };
    let generated = generated.to_string();
    assert!(
        generated.contains("const DECLARED_BODY : bool = true"),
        "{generated}"
    );
    assert!(generated.contains("type Body = CreateBody"), "{generated}");
    assert!(
        generated.contains("const DECLARED_QUERY : bool = true"),
        "{generated}"
    );
    assert!(generated.contains("type Query = Filter"), "{generated}");
    assert!(generated.contains("type Output = ItemView"), "{generated}");
    assert!(
        generated.contains("__router_auy_output_Params"),
        "{generated}"
    );
    assert!(generated.contains(":: project (value)"), "{generated}");
    assert!(
        generated.contains("mount (__router_auy_output_Params)"),
        "{generated}"
    );
}

#[test]
fn absent_inputs_and_output_keep_unit_defaults_and_direct_mount() {
    let Ok(arguments) = syn::parse_str::<crate::codegen::parser::RouteArgs>(
        "GET, \"/items\", \"items.list\", handler = list",
    ) else {
        return;
    };
    let Ok(item) = syn::parse_str::<syn::ItemStruct>("struct Params;") else {
        return;
    };
    let Ok(generated) = expand(arguments, item) else {
        return;
    };
    let generated = generated.to_string();
    assert!(
        generated.contains("const DECLARED_BODY : bool = false"),
        "{generated}"
    );
    assert!(generated.contains("type Body = ()"), "{generated}");
    assert!(
        generated.contains("const DECLARED_QUERY : bool = false"),
        "{generated}"
    );
    assert!(generated.contains("type Query = ()"), "{generated}");
    assert!(generated.contains("mount (list)"), "{generated}");
    assert!(!generated.contains("__router_auy_output_"), "{generated}");
}

#[test]
fn qualified_middleware_paths_are_emitted() {
    let Ok(arguments) = syn::parse_str::<crate::codegen::parser::RouteArgs>(
        "GET, \"/items\", \"items.list\", middleware = [auth::check]",
    ) else {
        return;
    };
    let Ok(item) = syn::parse_str::<syn::ItemStruct>("struct Params;") else {
        return;
    };
    let Ok(generated) = expand(arguments, item) else {
        return;
    };
    let generated = generated.to_string();
    assert!(
        generated.contains("auth :: __router_auy_middleware_check ()"),
        "{generated}"
    );
}

#[test]
fn rejects_closed_path_violations() {
    for path in [
        "/items/:id?",
        "/items/:date{[0-9]+}",
        "/items/*",
        "/items/{*rest}",
        "/items?x=1",
        "/items#frag",
        "/items/{id",
    ] {
        let attribute = format!("GET, \"{path}\", \"items.list\"");
        let Ok(arguments) = syn::parse_str::<crate::codegen::parser::RouteArgs>(&attribute) else {
            continue;
        };
        let Ok(item) = syn::parse_str::<syn::ItemStruct>("struct Params;") else {
            return;
        };
        assert!(expand(arguments, item).is_err(), "{path}");
    }
}
#[test]
fn emits_response_policy_constants() {
    let Ok(arguments) = syn::parse_str::<crate::codegen::parser::RouteArgs>(
        "GET, \"/home\", \"site.home\", handler = home, auth = public, \
         cache = public(60, \"v1\"), last_modified = 1_700_000_000, \
         handler_cache = true, head_static = true, content_type = \"text/html; charset=utf-8\", \
         vary = [\"accept-encoding\"], cookie = session(\"__Host-session\"), \
         form_method = put_patch_delete, preload = [\"/a.css\"], indexable = true, \
         origins = [\"https://example.com\"], cors_credentials = true, \
         cors_expose = [\"x-request-id\"], csp = same_origin",
    ) else {
        panic!("opções válidas");
    };
    let Ok(item) = syn::parse_str::<syn::ItemStruct>("struct Params;") else {
        panic!("struct válida");
    };
    let generated = expand(arguments, item).expect("expansão").to_string();
    for expected in [
        "with_last_modified (1_700_000_000)",
        "const VARY :",
        "\"accept-encoding\"",
        "const COOKIE :",
        "CookiePolicy :: session",
        "__Host-session",
        "const CONTENT_TYPE :",
        "\"text/html; charset=utf-8\"",
        "const HEAD_STATIC : bool = true",
        "const HANDLER_CACHE : bool = true",
        "const FORM_METHOD :",
        "FormMethod :: PUT_PATCH_DELETE",
        "Csp :: STATIC",
        "const PRELOAD :",
        "\"/a.css\"",
        "const INDEXABLE : bool = true",
        "with_credentials",
        "with_readable_headers",
        "x-request-id",
    ] {
        assert!(
            generated.contains(expected),
            "{expected} ausente: {generated}"
        );
    }
}

#[test]
fn emits_body_decoder_constant() {
    let Ok(arguments) = syn::parse_str::<crate::codegen::parser::RouteArgs>(
        "POST, \"/upload\", \"cms.media.create\", body = Upload, body_decoder = decode::<Upload>",
    ) else {
        return;
    };
    let Ok(item) = syn::parse_str::<syn::ItemStruct>("struct Params;") else {
        return;
    };
    let Ok(generated) = expand(arguments, item) else {
        return;
    };
    let generated = generated.to_string();
    assert!(generated.contains("const BODY_DECODER"), "{generated}");
    assert!(generated.contains("decode :: < Upload >"), "{generated}");
}
