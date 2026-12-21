use super::*;

#[test]
fn ip_policy_type_is_available_to_adapter() {
    let policy = IpPolicySet::parse(IpPolicy::allow(&["10.0.0.0/8"])).expect("policy");
    assert!(policy.allows("10.1.2.3".parse().expect("ip")));
}

#[tokio::test]
async fn csrf_exemption_skips_validation_with_declared_origin() {
    let app = Routes::new(())
        .with_authorizer(Arc::new(AllowAll))
        .with_auth_challenge("Bearer realm=\"test\"")
        .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
        .with_canonical_origin("https://api.example")
        .mount_raw::<SecureMutate, _, _>(mutate_item)
        .finish()
        .expect("app");
    let response = app
        .clone()
        .into_axum()
        .oneshot(mutate_request())
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn unexempted_mutation_without_token_is_rejected() {
    let app = Routes::new(())
        .with_authorizer(Arc::new(AllowAll))
        .with_auth_challenge("Bearer realm=\"test\"")
        .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
        .with_canonical_origin("https://api.example")
        .mount_raw::<StrictMutate, _, _>(mutate_item)
        .finish()
        .expect("app");
    let response = app
        .clone()
        .into_axum()
        .oneshot(mutate_request())
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn authenticated_mutation_requires_csrf_at_boot() {
    let result = Routes::new(())
        .with_authorizer(Arc::new(AllowAll))
        .mount_raw::<StrictMutate, _, _>(mutate_item)
        .finish();
    assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
}

#[tokio::test]
async fn security_headers_cover_route_and_fallback() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<ItemParams, _, _>(show_item)
        .finish()
        .expect("app");
    let router = app.into_axum();
    let matched = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/items/1")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(
        matched
            .headers()
            .get(header::STRICT_TRANSPORT_SECURITY)
            .and_then(|value| value.to_str().ok()),
        Some("max-age=63072000")
    );
    assert!(
        matched
            .headers()
            .contains_key("cross-origin-resource-policy")
    );
    // COOP é header de documento: não sai em resposta JSON.
    assert!(!matched.headers().contains_key("cross-origin-opener-policy"));
    let missing = router
        .oneshot(
            Request::builder()
                .uri("/missing")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert!(
        missing
            .headers()
            .contains_key("cross-origin-resource-policy")
    );
    assert_eq!(
        missing
            .headers()
            .get(header::STRICT_TRANSPORT_SECURITY)
            .and_then(|value| value.to_str().ok()),
        Some("max-age=63072000")
    );
}

#[test]
fn late_with_is_rejected_at_finish() {
    let result = Routes::new(())
        .mount_raw::<ItemParams, _, _>(show_item)
        .with_canonical_origin("https://example.com")
        .finish();
    assert!(matches!(
        result,
        Err(RouteError::UnsafeManifest {
            reason: "configuração declarada depois do mount"
        })
    ));
}

#[tokio::test]
async fn guard_denial_carries_canonical_headers() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<Mutate, _, _>(mutate_item)
        .finish()
        .expect("app");
    let response = request(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/items/1")
            .header(header::ORIGIN, "https://evil.example"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        response.headers()["cross-origin-resource-policy"],
        "same-origin"
    );
    assert_eq!(
        response.headers()[header::STRICT_TRANSPORT_SECURITY],
        "max-age=63072000"
    );
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );
    assert_eq!(
        response.headers()[header::REFERRER_POLICY],
        "strict-origin-when-cross-origin"
    );
    assert!(has_origin_vary(&response));
}

#[tokio::test]
async fn handler_cannot_weaken_security_headers() {
    async fn weak_handler(_params: ItemParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header("cross-origin-resource-policy", "cross-origin")
            .header("cross-origin-opener-policy", "unsafe-none")
            .header("permissions-policy", "*")
            .header(header::STRICT_TRANSPORT_SECURITY, "max-age=0")
            .header("x-handler-note", "kept")
            .body(Body::from("<p>ok</p>"))
            .expect("response")
    }
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<HandlerHtml, _, _>(weak_handler)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["cross-origin-resource-policy"],
        "same-origin"
    );
    assert_eq!(
        response.headers()["cross-origin-opener-policy"],
        "same-origin"
    );
    assert_ne!(response.headers()["permissions-policy"], "*");
    assert_eq!(
        response.headers()[header::STRICT_TRANSPORT_SECURITY],
        "max-age=63072000"
    );
    assert_eq!(response.headers()["x-handler-note"], "kept");
}

#[tokio::test]
async fn no_origin_response_still_varies_by_origin() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<CrossOrigin, _, _>(show_item)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        !response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
    assert!(has_origin_vary(&response));
    let preflight = request(
        &app,
        Request::builder().method(Method::OPTIONS).uri("/items/1"),
    )
    .await;
    assert_eq!(preflight.status(), StatusCode::NO_CONTENT);
    assert!(has_origin_vary(&preflight));
}

#[tokio::test]
async fn canonical_redirect_carries_security_headers() {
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
            .header(header::HOST, "other.example"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        "https://example.com/items/1"
    );
    assert_eq!(
        response.headers()["cross-origin-resource-policy"],
        "same-origin"
    );
    assert_eq!(
        response.headers()[header::STRICT_TRANSPORT_SECURITY],
        "max-age=63072000"
    );
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );
    assert!(has_origin_vary(&response));
}

#[tokio::test]
async fn special_and_worker_carry_security_headers() {
    let asset = crate::asset::Asset::new(
        "self.addEventListener('install', () => {});",
        "text/javascript",
        None,
    )
    .expect("asset");
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount_raw::<ItemParams, _, _>(show_item)
        .special(crate::special::SpecialFile::robots())
        .service_worker(asset)
        .finish()
        .expect("app");
    for uri in ["/robots.txt", "/sw.js"] {
        let first = request(&app, Request::builder().uri(uri)).await;
        assert!(first.status().is_success(), "{uri}");
        assert_eq!(
            first.headers()["cross-origin-resource-policy"],
            "same-origin",
            "{uri}"
        );
        assert_eq!(
            first.headers()[header::STRICT_TRANSPORT_SECURITY],
            "max-age=63072000",
            "{uri}"
        );
        assert_eq!(
            first.headers()[header::X_CONTENT_TYPE_OPTIONS],
            "nosniff",
            "{uri}"
        );
        let etag = first.headers().get(header::ETAG).cloned().expect("etag");
        let revalidated = request(
            &app,
            Request::builder()
                .uri(uri)
                .header(header::IF_NONE_MATCH, etag),
        )
        .await;
        assert_eq!(revalidated.status(), StatusCode::NOT_MODIFIED, "{uri}");
        assert_eq!(
            revalidated.headers()["cross-origin-resource-policy"],
            "same-origin",
            "{uri}"
        );
        assert_eq!(
            revalidated.headers()[header::STRICT_TRANSPORT_SECURITY],
            "max-age=63072000",
            "{uri}"
        );
    }
}

#[tokio::test]
async fn bearer_header_is_not_authority_evidence() {
    let app = Routes::new(())
        .with_authorizer(Arc::new(AllowAll))
        .with_auth_challenge("Bearer realm=\"test\"")
        .with_csrf(CsrfConfig::new(CSRF_SECRET.to_vec(), "__Host-session"))
        .with_canonical_origin("https://api.example")
        .mount_raw::<StrictMutate, _, _>(mutate_item)
        .finish()
        .expect("app");
    let request = Request::builder()
        .method(Method::POST)
        .uri("/items/1")
        .header(header::ORIGIN, "https://api.example")
        .header(header::COOKIE, "__Host-session=session-1")
        .header(header::AUTHORIZATION, "Bearer attacker-supplied")
        .body(Body::empty())
        .expect("request");
    assert_eq!(
        request_with(&app, request).await.status(),
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn non_utf8_origin_is_denied_by_the_gate() {
    let request = Request::builder()
        .uri("/items/1")
        .header(
            header::ORIGIN,
            HeaderValue::from_bytes(b"\xff").expect("bytes"),
        )
        .body(Body::empty())
        .expect("request");
    assert_eq!(
        request_with(&app(), request).await.status(),
        StatusCode::FORBIDDEN
    );
}
