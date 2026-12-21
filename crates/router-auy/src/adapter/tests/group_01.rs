use super::*;

#[tokio::test]
async fn stateful_app_is_built_with_state() {
    let counter = Counter::default();
    let app = Routes::new(counter.clone())
        .mount_raw::<CountParams, _, _>(count)
        .finish()
        .expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .uri("/count")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(counter.0.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn route_attribute_declares_the_contract() {
    let app = Routes::new(()).mount(macro_route).finish().expect("app");
    let response = request(&app, Request::builder().uri("/macro")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "ok");
}

#[tokio::test]
async fn ctx_bundles_params_query_body_and_metadata() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount(ctx_route)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/ctx?x=1")
            .header(header::ORIGIN, "https://example.com")
            .header(header::COOKIE, "__Host-session=abc; other=1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"a":2}"#))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "POST 1 2 abc");
}

#[tokio::test]
async fn ctx_maps_malformed_json_to_route_error() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount(ctx_route)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/ctx?x=1")
            .header(header::ORIGIN, "https://example.com")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{"))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let envelope = body_text(response).await;
    assert!(envelope.contains("json inválido"), "{envelope}");
}

#[tokio::test]
async fn queries_keep_repeated_values_in_order() {
    let app = queries_app();
    let response = request(&app, Request::builder().uri("/queries?tags=A&tags=B")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "[\"A\", \"B\"]|[]");
}

#[tokio::test]
async fn ctx_queries_returns_empty_for_missing_key() {
    let app = queries_app();
    let response = request(&app, Request::builder().uri("/queries?other=1")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "[]|[]");
}

#[tokio::test]
async fn ctx_queries_percent_decodes_values() {
    let app = queries_app();
    let response = request(
        &app,
        Request::builder().uri("/queries?tags=A%20B&tags=C%2BD"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "[\"A B\", \"C+D\"]|[]");
}

#[tokio::test]
async fn ctx_queries_rejects_invalid_scalar() {
    let app = queries_app();
    let response = request(&app, Request::builder().uri("/queries?nums=7&nums=nope")).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let envelope = body_text(response).await;
    assert!(
        envelope.contains("valor de query repetida inválido"),
        "{envelope}"
    );
}

#[tokio::test]
async fn middleware_is_ordered_and_pending_applies_to_one_mount() {
    let global: ErasedMiddleware = global_mw;
    let pending: ErasedMiddleware = pending_mw;
    let app = Routes::new(())
        .with_middleware([global])
        .with_route_middleware([pending])
        .mount_raw::<MwOneParams, _, _>(mw_one)
        .mount_raw::<MwTwoParams, _, _>(mw_two)
        .finish()
        .expect("app");

    let first = request(&app, Request::builder().uri("/mw-one")).await;
    assert_eq!(body_text(first).await, "1:1");
    let second = request(&app, Request::builder().uri("/mw-two")).await;
    assert_eq!(body_text(second).await, "1:none");
}

#[tokio::test]
async fn middleware_error_skips_handler_and_keeps_canonical_security() {
    let deny: ErasedMiddleware = deny_mw;
    let app = Routes::new(())
        .with_middleware([deny])
        .mount_raw::<MwOneParams, _, _>(mw_one)
        .finish()
        .expect("app");

    let response = request(&app, Request::builder().uri("/mw-one")).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        response
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|value| value.to_str().ok()),
        Some("nosniff")
    );
    assert_ne!(body_text(response).await, "1:1");
}

#[tokio::test]
async fn middleware_is_skipped_on_conditional_not_modified() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    fn counted(_request: &mut Request) -> BoxedMiddlewareFuture<'_> {
        CALLS.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { Ok(()) })
    }

    CALLS.store(0, Ordering::SeqCst);
    let counted: ErasedMiddleware = counted;
    let app = Routes::new(())
        .with_middleware([counted])
        .mount_raw::<PublicParams, _, _>(public_item)
        .finish()
        .expect("app");

    let first = request(&app, Request::builder().uri("/items/1")).await;
    let etag = first.headers().get(header::ETAG).cloned().expect("etag");
    let second = request(
        &app,
        Request::builder()
            .uri("/items/1")
            .header(header::IF_NONE_MATCH, etag),
    )
    .await;
    assert_eq!(second.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn matched_operation_returns_ok() {
    let response = app()
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .uri("/items/1")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
}

#[tokio::test]
async fn head_runs_the_handler_and_drops_the_body() {
    let response = app()
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .method(Method::HEAD)
                .uri("/items/1")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "");
}

#[tokio::test]
async fn unknown_path_lists_options() {
    let response = app()
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .uri("/missing")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = body_text(response).await;
    assert!(body.contains("unmatched.operation"), "{body}");
    assert!(!body.contains("show_item"), "{body}");
}

#[tokio::test]
async fn method_not_allowed_keeps_allow() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<Mutate, _, _>(mutate_item)
        .finish()
        .expect("app");
    let response = app
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .uri("/items/1")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        response
            .headers()
            .get(header::ALLOW)
            .and_then(|v| v.to_str().ok()),
        Some("OPTIONS, POST")
    );
}

#[tokio::test]
async fn options_is_automatic_with_complete_allow() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<Mutate, _, _>(mutate_item)
        .finish()
        .expect("app");
    let response = request(
        &app,
        Request::builder().method(Method::OPTIONS).uri("/items/1"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        response
            .headers()
            .get(header::ALLOW)
            .and_then(|v| v.to_str().ok()),
        Some("OPTIONS, POST")
    );
    assert!(
        !response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
}

#[tokio::test]
async fn preflight_answers_only_declared_origin() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<CrossOrigin, _, _>(show_item)
        .finish()
        .expect("app");
    for (origin, expected) in [
        ("https://api.example", true),
        ("https://evil.example", false),
    ] {
        let response = request(
            &app,
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/items/1")
                .header(header::ORIGIN, origin)
                .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
                .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            response
                .headers()
                .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN),
            expected,
            "{origin}"
        );
        if expected {
            assert_eq!(
                response.headers()[header::ACCESS_CONTROL_ALLOW_METHODS],
                "GET, HEAD, OPTIONS"
            );
            assert_eq!(
                response.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS],
                "content-type"
            );
        }
    }
}

#[tokio::test]
async fn cors_headers_cover_the_actual_response() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<CrossOrigin, _, _>(show_item)
        .finish()
        .expect("app");
    for (origin, allowed) in [
        ("https://api.example", true),
        ("https://evil.example", false),
    ] {
        let response = request(
            &app,
            Request::builder()
                .uri("/items/1")
                .header(header::ORIGIN, origin),
        )
        .await;
        assert_eq!(
            response
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|value| value.to_str().ok()),
            allowed.then_some(origin),
            "{origin}"
        );
        assert!(
            response
                .headers()
                .get_all(header::VARY)
                .iter()
                .any(|value| value
                    .to_str()
                    .is_ok_and(|text| text.split(',').any(|item| item.trim() == "Origin"))),
            "{origin}"
        );
    }
}
