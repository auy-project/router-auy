use super::*;

#[tokio::test]
async fn preload_link_only_for_static_asset() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .with_nonce_source(Arc::new(FixedNonce))
        .assets("/assets", asset_manifest())
        .mount_raw::<PreloadRoute, _, _>(html_page)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::LINK],
        "</assets/app.js>; rel=preload; as=script"
    );
}

#[tokio::test]
async fn versioned_preload_keeps_asset_type() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .with_nonce_source(Arc::new(FixedNonce))
        .assets("/assets", asset_manifest())
        .mount_raw::<VersionedPreloadRoute, _, _>(html_page)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::LINK],
        "</assets/app.js?v=abcd1234abcd>; rel=preload; as=script"
    );
}

#[tokio::test]
async fn speculation_rules_header_is_declared() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<SpeculationRoute, _, _>(show_item)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(
        response.headers()["speculation-rules"],
        "\"/assets/rules.json\""
    );
}

#[tokio::test]
async fn response_headers_are_written_once() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<ItemParams, _, _>(show_item)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    for name in [
        header::CONTENT_TYPE,
        header::CACHE_CONTROL,
        header::ETAG,
        header::X_CONTENT_TYPE_OPTIONS,
        header::CONTENT_SECURITY_POLICY,
        header::REFERRER_POLICY,
        header::VARY,
    ] {
        assert!(
            response.headers().get_all(&name).iter().count() <= 1,
            "{name} escrito duas vezes"
        );
    }
}

#[test]
fn method_properties_are_single_source() {
    assert!(MethodProperties::of(&Method::GET).safe);
    assert!(MethodProperties::of(&Method::OPTIONS).safe);
    assert!(!MethodProperties::of(&Method::POST).safe);
    assert!(MethodProperties::of(&Method::PUT).idempotent);
    assert!(!MethodProperties::of(&Method::POST).idempotent);
}

#[tokio::test]
async fn special_files_are_served_from_registry() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<ItemParams, _, _>(show_item)
        .special(crate::special::SpecialFile::robots())
        .special(crate::special::SpecialFile::sitemap())
        .finish()
        .expect("app");
    let robots = request(&app, Request::builder().uri("/robots.txt")).await;
    assert_eq!(robots.status(), StatusCode::OK);
    assert_eq!(
        robots.headers()[header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );
    assert_eq!(
        robots.headers()[header::CACHE_CONTROL],
        "public, max-age=300"
    );
    let etag = robots.headers()[header::ETAG].clone();
    let text = body_text(robots).await;
    assert!(text.contains("User-agent: *"));
    assert!(text.contains("Sitemap: https://example.com/sitemap.xml"));
    let head = request(
        &app,
        Request::builder().method(Method::HEAD).uri("/robots.txt"),
    )
    .await;
    assert_eq!(head.status(), StatusCode::OK);
    assert_eq!(body_text(head).await, "");
    let revalidated = request(
        &app,
        Request::builder()
            .uri("/robots.txt")
            .header(header::IF_NONE_MATCH, etag),
    )
    .await;
    assert_eq!(revalidated.status(), StatusCode::NOT_MODIFIED);
    let options = request(
        &app,
        Request::builder()
            .method(Method::OPTIONS)
            .uri("/robots.txt"),
    )
    .await;
    assert_eq!(options.status(), StatusCode::NO_CONTENT);
    assert_eq!(options.headers()[header::ALLOW], "GET, HEAD, OPTIONS");
    let missing = request(&app, Request::builder().uri("/.well-known/unknown.json")).await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn duplicate_special_path_fails_boot() {
    let result = Routes::new(())
        .mount_raw::<ItemParams, _, _>(show_item)
        .special(crate::special::SpecialFile::declared(
            crate::special::SpecialPath::LlmsTxt,
            "a",
        ))
        .special(crate::special::SpecialFile::declared(
            crate::special::SpecialPath::LlmsTxt,
            "b",
        ))
        .finish();
    assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
}

#[tokio::test]
async fn authenticated_route_requires_authorizer_at_boot() {
    struct Secured;

    impl Sealed for Secured {}

    impl RouteSpec for Secured {
        const OP: OperationId = OperationId::from_static("secured");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Authenticated;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        type Params = ItemParams;
        type Body = ();
        type Query = ();
        type Output = http::Response<Body>;
    }

    let result = Routes::new(())
        .mount_raw::<Secured, _, _>(show_item)
        .finish();
    assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
}

#[tokio::test]
async fn head_matches_get_status_and_drops_body() {
    async fn missing(_params: ItemParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::from("nope"))
            .expect("response")
    }
    let app = Routes::new(())
        .mount_raw::<ItemParams, _, _>(missing)
        .finish()
        .expect("app");
    let get = app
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
    let head = app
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
    assert_eq!(get.status(), StatusCode::NOT_FOUND);
    assert_eq!(head.status(), get.status());
    assert_eq!(body_text(head).await, "");
}

#[tokio::test]
async fn set_cookie_without_policy_is_rejected() {
    async fn with_cookie(_params: ItemParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .header(header::SET_COOKIE, "evil=1; Domain=example.com; Path=/")
            .body(Body::empty())
            .expect("response")
    }
    let app = Routes::new(())
        .mount_raw::<ItemParams, _, _>(with_cookie)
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
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn etag_is_per_url_and_304_keeps_baseline_headers() {
    let app = Routes::new(())
        .mount_raw::<PublicParams, _, _>(public_item)
        .finish()
        .expect("app");
    let first = app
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
    let second = app
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .uri("/items/2")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    let first_etag = first.headers().get(header::ETAG).cloned().expect("etag");
    let second_etag = second.headers().get(header::ETAG).cloned().expect("etag");
    assert_ne!(first_etag, second_etag);

    let not_modified = app
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .uri("/items/1")
                .header(header::IF_NONE_MATCH, first_etag)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(not_modified.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        not_modified
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|value| value.to_str().ok()),
        Some("nosniff")
    );
    assert!(not_modified.headers().contains_key(header::ETAG));
}

#[tokio::test]
async fn not_modified_skips_the_handler() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let handler = move |_params: PublicParams| {
        let counter = Arc::clone(&counter);
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            http::Response::builder()
                .status(StatusCode::OK)
                .body(Body::from("ok"))
                .expect("response")
        }
    };
    let app = Routes::new(())
        .mount_raw::<PublicParams, _, _>(handler)
        .finish()
        .expect("app");
    let first = app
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
    let etag = first.headers().get(header::ETAG).cloned().expect("etag");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let second = app
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .uri("/items/1")
                .header(header::IF_NONE_MATCH, etag)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(second.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn event_budget_ends_the_body() {
    let app = Routes::new(())
        .mount_raw::<StreamingParams, _, _>(stream_one)
        .finish()
        .expect("app");
    let response = app
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .uri("/stream")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    let error = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect_err("limite");
    assert!(error.to_string().contains("limite"));
}
