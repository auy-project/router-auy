use super::*;

use crate::asset::AssetVersion;

fn asset_uri() -> String {
    format!(
        "/assets/css/app.css?v={}",
        AssetVersion::from_bytes(b"body{}")
    )
}

#[cfg(feature = "serve")]
#[tokio::test]
async fn serve_exposes_peer_ip() {
    #[derive(Clone, Debug, Deserialize)]
    struct PeerParams;

    impl<S> FromRequestParts<S> for PeerParams
    where
        S: Send + Sync,
    {
        type Rejection = Infallible;

        fn from_request_parts(
            _parts: &mut Parts,
            _state: &S,
        ) -> impl Future<Output = Result<Self, Self::Rejection>> {
            std::future::ready(Ok(Self))
        }
    }

    impl PathParams for PeerParams {
        const PATH: &'static str = "/peer";

        fn to_uri(&self) -> Uri {
            Uri::from_static("/peer")
        }
    }

    impl Sealed for PeerParams {}

    impl RouteSpec for PeerParams {
        const OP: OperationId = OperationId::from_static("peer.ip");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        type Params = Self;
        type Body = ();
        type Query = ();
        type Output = Response;
    }

    async fn peer(ClientIp(ip): ClientIp) -> Response {
        ip.map_or_else(|| "none".to_owned(), |ip| ip.to_string())
            .into_response()
    }

    let app = Routes::new(())
        .mount_raw::<PeerParams, _, _>(peer)
        .finish()
        .expect("app");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(app.serve(listener));
    let response = tokio::task::spawn_blocking(move || {
        use std::io::{Read as _, Write as _};
        let mut stream = std::net::TcpStream::connect(addr).expect("connect");
        stream
            .write_all(b"GET /peer HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .expect("write");
        let mut out = String::new();
        stream.read_to_string(&mut out).expect("read");
        out
    })
    .await
    .expect("client");
    assert!(response.ends_with("127.0.0.1"), "{response}");
    server.abort();
}

#[tokio::test]
async fn conflicting_route_names_the_owner() {
    #[derive(Clone, Debug, Deserialize)]
    struct OtherParams;

    impl<S> FromRequestParts<S> for OtherParams
    where
        S: Send + Sync,
    {
        type Rejection = Infallible;

        fn from_request_parts(
            _parts: &mut Parts,
            _state: &S,
        ) -> impl Future<Output = Result<Self, Self::Rejection>> {
            std::future::ready(Ok(Self))
        }
    }

    impl PathParams for OtherParams {
        const PATH: &'static str = "/items/{name}";

        fn to_uri(&self) -> Uri {
            Uri::from_static("/items/1")
        }
    }

    impl Sealed for OtherParams {}

    impl RouteSpec for OtherParams {
        const OP: OperationId = OperationId::from_static("other_item");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        type Params = Self;
        type Body = ();
        type Query = ();
        type Output = http::Response<Body>;
    }

    async fn other_item(_params: OtherParams) -> http::Response<Body> {
        http::Response::builder()
            .status(StatusCode::OK)
            .body(Body::empty())
            .expect("response")
    }

    let result = Routes::new(())
        .mount_raw::<ItemParams, _, _>(show_item)
        .mount_raw::<OtherParams, _, _>(other_item)
        .finish();
    let error = result.err().expect("conflito");
    assert!(matches!(
        error,
        RouteError::RouteConflict { with, .. }
            if with == OperationId::from_static("show_item")
    ));
}

#[tokio::test]
async fn consequential_without_ledger_is_rejected_at_boot() {
    let result = Routes::new(())
        .mount_raw::<Consequential, _, _>(show_item)
        .finish();
    assert!(matches!(result, Err(RouteError::UnsafeManifest { .. })));
}

#[tokio::test]
async fn confirmed_effect_reaches_the_handler() {
    assert_eq!(
        run_effect(EffectDecision::Confirmed).await,
        (StatusCode::OK, 1)
    );
}

#[tokio::test]
async fn pending_effect_stops_before_the_handler() {
    let (status, calls) = run_effect(EffectDecision::Pending {
        id: "confirm-1".to_owned(),
        diff: "- a\n+ b".to_owned(),
    })
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(calls, 0);
}

#[tokio::test]
async fn denied_effect_is_forbidden() {
    assert_eq!(
        run_effect(EffectDecision::Denied).await,
        (StatusCode::FORBIDDEN, 0)
    );
}

#[tokio::test]
async fn asset_is_served_with_content_identity() {
    let version = AssetVersion::from_bytes(b"body{}");
    let app = asset_app().finish().expect("app");
    let response = app
        .clone()
        .into_axum()
        .oneshot(
            Request::builder()
                .uri(format!("/assets/css/app.css?v={version}"))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers();
    assert!(headers.get(header::ETAG).is_some());
    assert_eq!(
        headers
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("public, max-age=31536000, immutable")
    );
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("text/css")
    );
    assert_eq!(
        headers
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()),
        Some("6")
    );
}

#[tokio::test]
async fn unversioned_asset_is_not_served() {
    let app = asset_app().finish().expect("app");
    for uri in ["/assets/css/app.css", "/assets/css/app.css?v=abc123"] {
        let response = app
            .clone()
            .into_axum()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn asset_mount_at_root_serves_decoded_keys() {
    let app = Routes::new(())
        .mount_raw::<StreamingParams, _, _>(stream_one)
        .assets("/", asset_manifest())
        .finish()
        .expect("app");
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/css/app.css?v={}",
                    AssetVersion::from_bytes(b"body{}")
                ))
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("text/css")
    );
    let traversal = app
        .oneshot(
            Request::builder()
                .uri("/%2e%2e/secret")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(traversal.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn asset_conditional_range_and_head() {
    let app = asset_app().finish().expect("app");
    let router = app.clone().into_axum();
    let first = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(asset_uri())
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    let etag = first.headers().get(header::ETAG).expect("etag").clone();
    let digest = first.headers().get(REPR_DIGEST).expect("digest").clone();
    assert!(digest.to_str().expect("ascii").starts_with("sha-256=:"));

    let not_modified = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(asset_uri())
                .header(header::IF_NONE_MATCH, etag)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(not_modified.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(not_modified.headers().get(REPR_DIGEST), Some(&digest));

    let partial = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(asset_uri())
                .header(header::RANGE, "bytes=0-1")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(partial.headers().get(REPR_DIGEST), Some(&digest));
    assert_eq!(
        partial
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok()),
        Some("bytes 0-1/6")
    );

    let unsatisfiable = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(asset_uri())
                .header(header::RANGE, "bytes=99-")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(unsatisfiable.status(), StatusCode::RANGE_NOT_SATISFIABLE);

    let invalid = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(asset_uri())
                .header(header::RANGE, "bytes=3-2")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(invalid.status(), StatusCode::RANGE_NOT_SATISFIABLE);

    let head = router
        .oneshot(
            Request::builder()
                .method(Method::HEAD)
                .uri(asset_uri())
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(head.status(), StatusCode::OK);
    assert_eq!(
        head.headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok()),
        Some("6")
    );
}

#[tokio::test]
async fn asset_unknown_and_traversal_are_404() {
    let app = asset_app().finish().expect("app");
    let router = app.clone().into_axum();
    for uri in [
        "/assets/missing.css",
        "/assets/..%2Fsecret",
        "/assets/css%2F..%2F..%2Fsecret",
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .body(Body::empty())
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}
