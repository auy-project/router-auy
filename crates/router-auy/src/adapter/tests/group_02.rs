use super::*;

#[tokio::test]
async fn cors_credentials_and_readable_headers_follow_the_declaration() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<CrossOriginRich, _, _>(show_item)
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
                .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
                .and_then(|value| value.to_str().ok()),
            allowed.then_some("true"),
            "{origin}"
        );
        assert_eq!(
            response
                .headers()
                .get(header::ACCESS_CONTROL_EXPOSE_HEADERS)
                .and_then(|value| value.to_str().ok()),
            allowed.then_some("x-request-id"),
            "{origin}"
        );
    }
}

#[tokio::test]
async fn preflight_with_unregistered_method_omits_cors_grant() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<CrossOrigin, _, _>(show_item)
        .finish()
        .expect("app");
    let response = request(
        &app,
        Request::builder()
            .method(Method::OPTIONS)
            .uri("/items/1")
            .header(header::ORIGIN, "https://api.example")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "DELETE"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let allow = response.headers()[header::ALLOW].to_str().expect("allow");
    assert!(allow.contains("GET"), "{allow}");
    assert!(allow.contains("OPTIONS"), "{allow}");
    assert!(
        !response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
    assert!(
        !response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_METHODS)
    );
}

#[tokio::test]
async fn handler_cache_html_still_receives_csp() {
    let app = Routes::new(())
        .with_nonce_source(Arc::new(FixedNonce))
        .mount_raw::<HandlerHtml, _, _>(handler_html)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let csp = response
        .headers()
        .get(header::CONTENT_SECURITY_POLICY)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    assert!(csp.contains("script-src"), "{csp}");
    assert!(csp.contains("nonce-test-nonce"), "{csp}");
}

#[tokio::test]
async fn trailing_slash_redirects_permanently() {
    let response = request(&app(), Request::builder().uri("/items/1/?tab=2")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()[header::LOCATION], "/items/1?tab=2");
}

#[tokio::test]
async fn canonical_host_redirects_only_when_asked() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .with_canonical_redirects()
        .mount_raw::<ItemParams, _, _>(show_item)
        .finish()
        .expect("app");
    let response = request(
        &app,
        Request::builder()
            .uri("/items/1")
            .header(header::HOST, "www.example.com"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://example.com/items/1"
    );
    let kept = request(
        &app,
        Request::builder()
            .uri("/items/1")
            .header(header::HOST, "example.com"),
    )
    .await;
    assert_eq!(kept.status(), StatusCode::OK);

    let ported = Routes::new(())
        .with_canonical_origin("http://127.0.0.1:26600")
        .with_canonical_redirects()
        .mount_raw::<ItemParams, _, _>(show_item)
        .finish()
        .expect("app");
    let kept = request(
        &ported,
        Request::builder()
            .uri("/items/1")
            .header(header::HOST, "127.0.0.1:26600"),
    )
    .await;
    assert_eq!(kept.status(), StatusCode::OK);
    let redirected = request(
        &ported,
        Request::builder()
            .uri("/items/1")
            .header(header::HOST, "127.0.0.1:9999"),
    )
    .await;
    assert_eq!(redirected.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        redirected.headers()[header::LOCATION],
        "http://127.0.0.1:26600/items/1"
    );
}

#[tokio::test]
async fn canonical_origin_normalizes_default_port_and_case() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .with_canonical_redirects()
        .mount_raw::<ItemParams, _, _>(show_item)
        .finish()
        .expect("app");
    for host in ["example.com:443", "EXAMPLE.COM:443"] {
        let kept = request(
            &app,
            Request::builder()
                .uri("/items/1")
                .header(header::HOST, host),
        )
        .await;
        assert_eq!(kept.status(), StatusCode::OK, "{host}");
    }
    let redirected = request(
        &app,
        Request::builder()
            .uri("/items/1")
            .header(header::HOST, "example.com:444"),
    )
    .await;
    assert_eq!(redirected.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        redirected.headers()[header::LOCATION],
        "https://example.com/items/1"
    );
}

#[tokio::test]
async fn canonical_origin_owned_normalizes_scheme_host_and_default_port_at_finish() {
    let origin = String::from("HTTPS://Example.COM:443");
    let app = Routes::new(())
        .with_canonical_origin(origin)
        .with_canonical_redirects()
        .mount_raw::<ItemParams, _, _>(show_item)
        .finish()
        .expect("app");
    let kept = request(
        &app,
        Request::builder()
            .uri("/items/1")
            .header(header::HOST, "example.com")
            .header(header::ORIGIN, "https://example.com"),
    )
    .await;
    assert_eq!(kept.status(), StatusCode::OK);
    assert_eq!(
        kept.headers()
            .get(header::STRICT_TRANSPORT_SECURITY)
            .and_then(|value| value.to_str().ok()),
        Some("max-age=63072000")
    );
    let denied = request(
        &app,
        Request::builder()
            .uri("/items/1")
            .header(header::HOST, "example.com")
            .header(header::ORIGIN, "https://evil.example"),
    )
    .await;
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let redirected = request(
        &app,
        Request::builder()
            .uri("/items/1")
            .header(header::HOST, "example.com:444"),
    )
    .await;
    assert_eq!(redirected.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        redirected.headers()[header::LOCATION],
        "https://example.com/items/1"
    );
    let invalid = Routes::new(())
        .with_canonical_origin(String::from("https://example.com/path"))
        .finish();
    assert!(matches!(invalid, Err(RouteError::UnsafeManifest { .. })));
}

#[test]
fn canonical_origin_rejects_path_and_lookalike_host() {
    for origin in [
        "https://example.com/",
        "https://example.com/path",
        "http://localhost.evil.test",
        "https://user@example.com",
    ] {
        let result = Routes::new(()).with_canonical_origin(origin).finish();
        assert!(
            matches!(result, Err(RouteError::UnsafeManifest { .. })),
            "{origin}"
        );
    }
}

#[tokio::test]
async fn form_method_override_is_opt_in_and_semantic() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<FormRoute, _, _>(echo_method)
        .finish()
        .expect("app");
    let overridden = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://example.com")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("_method=put"))
            .expect("request"),
    )
    .await;
    assert_eq!(overridden.status(), StatusCode::OK);
    assert_eq!(body_text(overridden).await, "PUT");
    let multipart = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/items/1")
                .header(header::ORIGIN, "https://example.com")
                .header(
                    header::CONTENT_TYPE,
                    "multipart/form-data; boundary=b",
                )
                .body(Body::from(
                    "--b\r\nContent-Disposition: form-data; name=\"_method\"\r\n\r\ndelete\r\n--b--\r\n",
                ))
                .expect("request"),
        )
        .await;
    assert_eq!(multipart.status(), StatusCode::OK);
    assert_eq!(body_text(multipart).await, "DELETE");
    let refused = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://example.com")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("_method=get"))
            .expect("request"),
    )
    .await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn form_method_stays_post_without_declaration() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<Mutate, _, _>(echo_method_mutate)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://example.com")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("_method=put"))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "POST");
}

#[tokio::test]
async fn teapot_is_a_normal_route() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<TeapotRoute, _, _>(teapot_handler)
        .finish()
        .expect("app");
    let get = request(&app, Request::builder().uri("/teapot?x=%3Cscript%3E")).await;
    assert_eq!(get.status(), StatusCode::IM_A_TEAPOT);
    assert_eq!(
        get.headers()[header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );
    assert_eq!(get.headers()[header::CONTENT_LENGTH], "13");
    assert_eq!(get.headers()[header::CACHE_CONTROL], "no-store");
    assert!(!get.headers().contains_key(header::LOCATION));
    assert!(!get.headers().contains_key(header::SET_COOKIE));
    assert_eq!(body_text(get).await, "I'm a teapot.");
    let head = request(&app, Request::builder().method(Method::HEAD).uri("/teapot")).await;
    assert_eq!(head.status(), StatusCode::IM_A_TEAPOT);
    assert_eq!(head.headers()[header::CONTENT_LENGTH], "13");
    assert_eq!(body_text(head).await, "");
    let post = request(&app, Request::builder().method(Method::POST).uri("/teapot")).await;
    assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(post.headers()[header::ALLOW], "GET, HEAD, OPTIONS");
    let missing = request(&app, Request::builder().uri("/missing")).await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    let options = request(
        &app,
        Request::builder().method(Method::OPTIONS).uri("/teapot"),
    )
    .await;
    assert_eq!(options.status(), StatusCode::NO_CONTENT);
    assert_eq!(options.headers()[header::ALLOW], "GET, HEAD, OPTIONS");
}

#[tokio::test]
async fn unauthorized_carries_www_authenticate() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .with_authorizer(Arc::new(DenyAuth))
        .with_auth_challenge("Bearer realm=\"api\"")
        .mount_raw::<SecureGet, _, _>(show_item)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers()[header::WWW_AUTHENTICATE],
        "Bearer realm=\"api\""
    );
}

#[tokio::test]
async fn retry_after_comes_from_policy() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .with_rate_limit(
            RateLimitPolicy::new(1, 1).with_retry_after(std::time::Duration::from_secs(7)),
            Arc::new(DenyLimit),
        )
        .mount_raw::<ItemParams, _, _>(show_item)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()[header::RETRY_AFTER], "7");
}

#[tokio::test]
async fn service_worker_is_revalidated() {
    let asset = crate::asset::Asset::new(
        "self.addEventListener('install', () => {});",
        "text/javascript",
        None,
    )
    .expect("asset");
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<ItemParams, _, _>(show_item)
        .service_worker(asset)
        .finish()
        .expect("app");
    let router = app.into_axum();
    let first = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/sw.js")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(first.headers()[header::CACHE_CONTROL], "no-cache");
    assert_eq!(first.headers()[header::CONTENT_TYPE], "text/javascript");
    let etag = first.headers()[header::ETAG].clone();
    let second = router
        .oneshot(
            Request::builder()
                .uri("/sw.js")
                .header(header::IF_NONE_MATCH, etag)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(second.status(), StatusCode::NOT_MODIFIED);
}
