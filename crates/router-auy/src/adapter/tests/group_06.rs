use super::*;

use crate::asset::AssetVersion;

#[tokio::test]
async fn http_envelope_does_not_leak_diagnostics_or_path() {
    let response = request(
        &app(),
        Request::builder()
            .method(Method::DELETE)
            .uri("/items/1?token=secret"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    let json: serde_json::Value = serde_json::from_slice(&bytes).expect("json");
    assert_eq!(json["code"], "unmatched.operation");
    assert!(json.get("reproduce").is_none());
    assert!(json.get("hint").is_none());
    assert!(
        !json["message"]
            .as_str()
            .unwrap_or_default()
            .contains("secret")
    );
}

#[test]
fn csp_nonce_debug_is_redacted() {
    let nonce = CspNonce(Arc::from("sensitive-nonce"));
    let debug = format!("{nonce:?}");
    assert!(!debug.contains("sensitive-nonce"));
}

#[tokio::test]
async fn middleware_runs_under_the_declared_timeout() {
    let slow: ErasedMiddleware = slow_middleware;
    let app = Routes::new(())
        .with_middleware([slow])
        .mount_raw::<TimedParams, _, _>(timed_handler)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/timed")).await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn permit_is_held_through_middleware() {
    let counting: ErasedMiddleware = counting_middleware;
    let app = Routes::new(())
        .with_middleware([counting])
        .mount_raw::<BudgetParams, _, _>(budget_handler)
        .finish()
        .expect("app");
    ACTIVE_MIDDLEWARE.store(0, Ordering::SeqCst);
    MAX_ACTIVE_MIDDLEWARE.store(0, Ordering::SeqCst);
    let (first, second) = tokio::join!(
        request(&app, Request::builder().uri("/budget")),
        request(&app, Request::builder().uri("/budget"))
    );
    let statuses = [first.status(), second.status()];
    assert_eq!(
        statuses
            .iter()
            .filter(|status| **status == StatusCode::OK)
            .count(),
        1
    );
    assert_eq!(
        statuses
            .iter()
            .filter(|status| **status == StatusCode::TOO_MANY_REQUESTS)
            .count(),
        1
    );
    assert_eq!(MAX_ACTIVE_MIDDLEWARE.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn declared_query_and_body_are_decoded_once() {
    let app = declared_app();
    let response = request_with(
        &app,
        declared_request("{\"name\":\"ok\"}", "application/json"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "7:ok:9");
}

#[tokio::test]
async fn declared_body_maps_media_size_and_syntax() {
    let app = declared_app();
    let malformed = request_with(&app, declared_request("{", "application/json")).await;
    assert_eq!(malformed.status(), StatusCode::BAD_REQUEST);
    let unsupported = request_with(&app, declared_request("ok", "text/plain")).await;
    assert_eq!(unsupported.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let oversized = request_with(
            &app,
            declared_request("{\"name\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}", "application/json"),
        )
        .await;
    assert_eq!(oversized.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn global_response_headers_cover_success_error_options_asset_and_304() {
    let app = Routes::new(())
        .with_response_headers([("x-owner", "global"), ("x-robots-tag", "none")])
        .mount_raw::<ItemParams, _, _>(show_item)
        .assets("/assets", asset_manifest())
        .finish()
        .expect("app");

    for (builder, status) in [
        (Request::builder().uri("/items/1"), StatusCode::OK),
        (Request::builder().uri("/missing"), StatusCode::NOT_FOUND),
        (
            Request::builder().method(Method::POST).uri("/items/1"),
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (
            Request::builder().method(Method::OPTIONS).uri("/items/1"),
            StatusCode::NO_CONTENT,
        ),
        (
            Request::builder().uri(format!(
                "/assets/css/app.css?v={}",
                AssetVersion::from_bytes(b"body{}")
            )),
            StatusCode::OK,
        ),
    ] {
        let response = request(&app, builder).await;
        assert_eq!(response.status(), status);
        assert_eq!(
            response.headers()["x-owner"].to_str().expect("ascii"),
            "global"
        );
        assert_eq!(
            response.headers()["x-robots-tag"].to_str().expect("ascii"),
            "none"
        );
    }

    let versioned = format!(
        "/assets/css/app.css?v={}",
        AssetVersion::from_bytes(b"body{}")
    );
    let first = request(&app, Request::builder().uri(&versioned)).await;
    let etag = first.headers()[header::ETAG].clone();
    let conditional = request(
        &app,
        Request::builder()
            .uri(&versioned)
            .header(header::IF_NONE_MATCH, etag),
    )
    .await;
    assert_eq!(conditional.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(
        conditional.headers()["x-owner"].to_str().expect("ascii"),
        "global"
    );
}

#[tokio::test]
async fn handler_header_wins_over_global_default() {
    let app = Routes::new(())
        .with_response_headers([("x-owner", "global"), ("x-extra", "default")])
        .mount_raw::<OverrideSpec, _, _>(override_item)
        .finish()
        .expect("app");
    let response = request(&app, Request::builder().uri("/items/1")).await;
    assert_eq!(
        response.headers()["x-owner"].to_str().expect("ascii"),
        "handler"
    );
    assert_eq!(
        response.headers()["x-extra"].to_str().expect("ascii"),
        "default"
    );
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS]
            .to_str()
            .expect("ascii"),
        "nosniff"
    );
}

#[test]
fn global_response_headers_reject_unsafe_pairs_at_boot() {
    for pair in [
        ("x-content-type-options", "nosniff"),
        ("strict-transport-security", "max-age=0"),
        ("bad name", "value"),
        ("x-owner", "bad\nvalue"),
    ] {
        let result = Routes::new(())
            .with_response_headers([pair])
            .mount_raw::<ItemParams, _, _>(show_item)
            .finish();
        assert!(
            matches!(result, Err(RouteError::UnsafeManifest { .. })),
            "{pair:?}"
        );
    }
}
