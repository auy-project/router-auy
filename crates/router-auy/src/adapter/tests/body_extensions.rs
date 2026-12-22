//! Extensões de corpo: stream público e decoder fornecido pelo consumidor.

use http_body_util::{BodyExt as _, Limited};

use super::*;
use crate::contract::{RequestBody, media_type};

#[crate::route(
    POST,
    "/body-stream",
    "test.body.stream",
    handler = body_stream_handler,
    auth = public,
    effect = mutating
)]
#[derive(Deserialize)]
struct BodyStreamParams;

async fn body_stream_handler(ctx: Ctx<BodyStreamParams>) -> RouteResult<Response> {
    let mut stream = ctx.body_stream();
    let mut received = Vec::new();
    while let Some(chunk) = stream.next().await {
        received.extend_from_slice(&chunk.expect("chunk"));
    }
    let body = String::from_utf8(received).expect("utf8");
    Ok((StatusCode::OK, body).into_response())
}

#[tokio::test]
async fn body_stream_yields_frames() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount(body_stream_handler)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/body-stream")
            .header(header::ORIGIN, "https://example.com")
            .body(Body::from("stream-abc"))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "stream-abc");
}

#[crate::route(
    POST,
    "/body-stream-bounded",
    "test.body.stream.bounded",
    handler = body_stream_bounded_handler,
    auth = public,
    effect = mutating,
    budget = (5, 16, 4)
)]
#[derive(Deserialize)]
struct BodyStreamBoundedParams;

async fn body_stream_bounded_handler(ctx: Ctx<BodyStreamBoundedParams>) -> RouteResult<Response> {
    let mut stream = ctx.body_stream();
    let mut received = 0usize;
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => received = received.saturating_add(bytes.len()),
            Err(RouteError::BodyTooLarge) => {
                return Ok((StatusCode::PAYLOAD_TOO_LARGE, received.to_string()).into_response());
            }
            Err(error) => return Err(error),
        }
    }
    Ok((StatusCode::OK, received.to_string()).into_response())
}

#[tokio::test]
async fn body_stream_enforces_route_budget() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount(body_stream_bounded_handler)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/body-stream-bounded")
            .header(header::ORIGIN, "https://example.com")
            .body(Body::from("123456"))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body_text(response).await, "0");
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct CustomBody {
    value: String,
}

fn decode_custom(
    parts: Parts,
    body: RequestBody,
    limit: usize,
) -> crate::contract::BodyFuture<CustomBody> {
    Box::pin(async move {
        if media_type(&parts.headers) != "application/x-custom" {
            return Err(RouteError::UnsupportedMediaType);
        }
        let bytes = Limited::new(body, limit)
            .collect()
            .await
            .map_err(|_| RouteError::BodyTooLarge)?
            .to_bytes();
        Ok(CustomBody {
            value: String::from_utf8_lossy(&bytes).into_owned(),
        })
    })
}

#[crate::route(
    POST,
    "/custom-body",
    "test.body.custom",
    handler = custom_body_handler,
    body = CustomBody,
    body_decoder = decode_custom,
    auth = public,
    effect = mutating
)]
#[derive(Deserialize)]
struct CustomBodyParams;

async fn custom_body_handler(ctx: Ctx<CustomBodyParams>) -> RouteResult<Response> {
    let body = ctx.decoded_body().expect("corpo decodificado");
    Ok((StatusCode::OK, body.value.clone()).into_response())
}

#[tokio::test]
async fn body_decoder_is_used() {
    let app = Routes::new(())
        .with_canonical_origin("https://example.com")
        .mount(custom_body_handler)
        .finish()
        .expect("app");
    let response = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/custom-body")
            .header(header::CONTENT_TYPE, "application/x-custom")
            .header(header::ORIGIN, "https://example.com")
            .body(Body::from("decoded"))
            .expect("request"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "decoded");

    let rejected = request_with(
        &app,
        Request::builder()
            .method(Method::POST)
            .uri("/custom-body")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ORIGIN, "https://example.com")
            .body(Body::from("{}"))
            .expect("request"),
    )
    .await;
    assert_eq!(rejected.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[cfg(feature = "multipart")]
mod multipart_decode {
    use super::*;
    use crate::multipart::{FromMultipart, decode};

    #[derive(Debug, Deserialize)]
    struct Upload {
        title: String,
    }

    impl FromMultipart for Upload {
        #[expect(
            clippy::excessive_nesting,
            reason = "loop de campos do formulário é sequencial"
        )]
        fn from_multipart(
            mut multipart: crate::multipart::MultipartStream,
        ) -> crate::multipart::MultipartFuture<Self> {
            Box::pin(async move {
                let mut title = String::new();
                while let Some(field) =
                    multipart
                        .next_field()
                        .await
                        .map_err(|_| RouteError::InvalidRequest {
                            reason: "multipart inválido",
                        })?
                {
                    if field.name() != Some("title") {
                        continue;
                    }
                    title = field.text().await.map_err(|_| RouteError::InvalidRequest {
                        reason: "multipart inválido",
                    })?;
                }
                Ok(Self { title })
            })
        }
    }

    #[crate::route(
        POST,
        "/upload",
        "test.body.upload",
        handler = upload_handler,
        body = Upload,
        body_decoder = decode::<Upload>,
        auth = public,
        effect = mutating
    )]
    #[derive(Deserialize)]
    struct UploadParams;

    #[derive(Debug, Deserialize)]
    struct UploadSize {
        bytes: usize,
    }

    impl FromMultipart for UploadSize {
        #[expect(
            clippy::excessive_nesting,
            clippy::arithmetic_side_effects,
            reason = "loop sequencial; contador limitado pelo orçamento da rota"
        )]
        fn from_multipart(
            mut multipart: crate::multipart::MultipartStream,
        ) -> crate::multipart::MultipartFuture<Self> {
            Box::pin(async move {
                let mut bytes = 0usize;
                while let Some(mut field) = multipart
                    .next_field()
                    .await
                    .map_err(crate::multipart::field_error)?
                {
                    while let Some(chunk) =
                        field.chunk().await.map_err(crate::multipart::field_error)?
                    {
                        bytes += chunk.len();
                    }
                }
                Ok(Self { bytes })
            })
        }
    }

    #[crate::route(
        POST,
        "/upload-large",
        "test.body.upload_large",
        handler = upload_large_handler,
        body = UploadSize,
        body_decoder = decode::<UploadSize>,
        budget = (3_200_000, 1_024, 4),
        auth = public,
        effect = mutating
    )]
    #[derive(Deserialize)]
    struct UploadLargeParams;

    async fn upload_large_handler(ctx: Ctx<UploadLargeParams>) -> RouteResult<Response> {
        let upload = ctx.decoded_body().expect("upload");
        Ok((StatusCode::OK, upload.bytes.to_string()).into_response())
    }

    #[tokio::test]
    async fn multipart_decoder_respects_route_budget_over_axum_default() {
        let app = Routes::new(())
            .with_canonical_origin("https://example.com")
            .mount(upload_large_handler)
            .finish()
            .expect("app");
        let boundary = "----router-auy-large";
        let payload = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"big.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n{}\r\n--{boundary}--\r\n",
            "x".repeat(2_500_000)
        );
        let response = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/upload-large")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::ORIGIN, "https://example.com")
                .body(Body::from(payload))
                .expect("request"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, "2500000");
    }

    #[tokio::test]
    async fn multipart_decoder_rejects_body_over_route_budget() {
        let app = Routes::new(())
            .with_canonical_origin("https://example.com")
            .mount(upload_large_handler)
            .finish()
            .expect("app");
        let boundary = "----router-auy-large";
        let payload = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"big.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n{}\r\n--{boundary}--\r\n",
            "x".repeat(3_300_000)
        );
        let response = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/upload-large")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::ORIGIN, "https://example.com")
                .body(Body::from(payload))
                .expect("request"),
        )
        .await;
        let status = response.status();
        let body = body_text(response).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "corpo: {body}");
    }

    async fn upload_handler(ctx: Ctx<UploadParams>) -> RouteResult<Response> {
        let upload = ctx.decoded_body().expect("upload");
        Ok((StatusCode::OK, upload.title.clone()).into_response())
    }

    #[tokio::test]
    async fn multipart_decoder_reads_declared_fields() {
        let app = Routes::new(())
            .with_canonical_origin("https://example.com")
            .mount(upload_handler)
            .finish()
            .expect("app");
        let boundary = "----router-auy-test";
        let payload = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nAta\r\n--{boundary}--\r\n"
        );
        let response = request_with(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri("/upload")
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .header(header::ORIGIN, "https://example.com")
                .body(Body::from(payload))
                .expect("request"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, "Ata");
    }
}
