//! Extensões de superfície: capability PUT, política por rota e allowlist CORS.

use super::*;

#[crate::route(
    PUT,
    "/upload/:token",
    "test.upload.capability",
    handler = upload_capability,
    auth = public,
    effect = mutating,
    csrf = capability("URL assinada de upload"),
    origins = ["https://app.example"],
    cors_allow_headers = ["content-type"],
    referrer_policy = no_referrer,
    corp = cross_origin
)]
#[derive(Deserialize)]
struct UploadCapabilityParams {
    token: String,
}

async fn upload_capability(ctx: Ctx<UploadCapabilityParams>) -> RouteResult<Response> {
    assert_eq!(ctx.params().token, "token123");
    Ok(http::Response::builder()
        .status(StatusCode::OK)
        .header("cross-origin-resource-policy", "same-origin")
        .header(header::REFERRER_POLICY, "unsafe-url")
        .body(Body::from("capability"))
        .expect("response"))
}

#[tokio::test]
async fn capability_route_skips_csrf_and_applies_route_policies() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount(upload_capability)
        .finish()
        .expect("app");
    let response = request(
        &app,
        Request::builder()
            .method(Method::PUT)
            .uri("/upload/token123"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(
        response.headers()["cross-origin-resource-policy"],
        "cross-origin"
    );
    assert_eq!(body_text(response).await, "capability");
}

#[tokio::test]
async fn preflight_grants_only_declared_request_headers() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount(upload_capability)
        .finish()
        .expect("app");
    let allowed = request(
        &app,
        Request::builder()
            .method(Method::OPTIONS)
            .uri("/upload/token123")
            .header(header::ORIGIN, "https://app.example")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "PUT")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type"),
    )
    .await;
    assert_eq!(allowed.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        allowed.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        "https://app.example"
    );
    assert_eq!(
        allowed.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS],
        "content-type"
    );

    let denied = request(
        &app,
        Request::builder()
            .method(Method::OPTIONS)
            .uri("/upload/token123")
            .header(header::ORIGIN, "https://app.example")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "PUT")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "x-evil"),
    )
    .await;
    assert_eq!(denied.status(), StatusCode::NO_CONTENT);
    assert!(
        !denied
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
    assert!(has_origin_vary(&denied));
}
