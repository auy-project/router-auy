//! Superfície de consumo: handler, middleware, estado e `Project` só com `router_auy`.
#![cfg(feature = "axum-adapter")]

use http_body_util::BodyExt as _;
use router_auy::contract::Project;
use router_auy::prelude::*;
use tower::ServiceExt as _;

#[derive(Clone, Copy)]
struct Site {
    greeting: &'static str,
}

#[derive(Clone, Copy)]
struct Other;

#[middleware]
async fn mark(request: &mut Request) -> Result<(), RouteError> {
    std::future::ready(()).await;
    request
        .headers_mut()
        .insert("x-mark", HeaderValue::from_static("1"));
    Ok(())
}

#[route(
    GET,
    "/surface",
    "surface.show",
    handler = show,
    auth = public,
    middleware = [mark],
    content_type = "text/plain; charset=utf-8"
)]
#[derive(Deserialize)]
struct Show;

async fn show(ctx: Ctx<Show>) -> RouteResult {
    assert!(ctx.state::<Other>().is_none());
    assert!(ctx.header("x-absent").is_none());
    let site = ctx.state::<Site>().ok_or(RouteError::InvalidRequest {
        reason: "estado montado",
    })?;
    let probe = ctx.header("x-probe").unwrap_or("none");
    let mark = ctx.header("x-mark").unwrap_or("none");
    Ok(response::text(format!("{}:{probe}:{mark}", site.greeting)))
}

#[route(
    GET,
    "/empty",
    "surface.empty",
    handler = empty_handler,
    auth = public
)]
#[derive(Deserialize)]
struct Empty;

async fn empty_handler(_: Ctx<Empty>) -> RouteResult {
    Ok(response::empty())
}

struct View;

impl Project for View {
    type Body = Body;

    fn project(self) -> Response<Body> {
        response::text("view")
    }
}

#[route(
    GET,
    "/view",
    "surface.view",
    handler = view_handler,
    auth = public,
    output = View,
    content_type = "text/plain; charset=utf-8"
)]
#[derive(Deserialize)]
struct ViewRoute;

#[allow(
    clippy::unused_async,
    reason = "handler assíncrono exigido pela macro de rota"
)]
async fn view_handler(_: Ctx<ViewRoute>) -> RouteResult<View> {
    Ok(View)
}

fn app() -> Result<App, RouteError> {
    let site = Site { greeting: "olá" };
    scope! { state: site, routes: [Show, Empty, ViewRoute] }.finish()
}

#[tokio::test]
async fn ctx_state_header_and_text_response_need_no_axum() {
    let response = app()
        .expect("app")
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/surface")
                .header("x-probe", "yes")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok()),
        Some("text/plain; charset=utf-8")
    );
    let body = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    assert_eq!(body.as_ref(), "olá:yes:1".as_bytes());
}

#[tokio::test]
async fn empty_and_projected_responses_use_router_surface() {
    let app = app().expect("app");

    let empty = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/empty")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(empty.status(), StatusCode::OK);
    assert!(
        empty
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes()
            .is_empty()
    );

    let view = app
        .oneshot(
            Request::builder()
                .uri("/view")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(view.status(), StatusCode::OK);
    assert_eq!(
        view.into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes()
            .as_ref(),
        b"view"
    );
}

#[allow(
    clippy::expect_used,
    reason = "teste com corpo em memória determinista"
)]
async fn body_text(response: Response) -> String {
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    String::from_utf8_lossy(&bytes).into_owned()
}

#[route(
    POST,
    "/item/:id",
    "surface.item",
    handler = item,
    auth = public,
    effect = mutating
)]
#[derive(Deserialize)]
struct Item {
    id: u64,
}

#[derive(Deserialize)]
struct ItemForm {
    name: String,
}

async fn item(ctx: Ctx<Item>) -> RouteResult {
    let id = ctx.params().id;
    let cookie = ctx.cookie("sess").unwrap_or("none").to_owned();
    let tags = ctx.queries::<String>("tag")?;
    let form: ItemForm = ctx.form().await?;
    Ok(response::text(format!(
        "{id}:{cookie}:{}:{}",
        tags.join(","),
        form.name
    )))
}

#[tokio::test]
async fn path_params_query_cookie_and_form_need_no_axum() {
    let app = scope! {
        state: (),
        with: [with_canonical_origin("https://example.com")],
        routes: [Item],
    }
    .finish()
    .expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/item/7?tag=a&tag=b")
                .header("origin", "https://example.com")
                .header("cookie", "sess=xyz")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("name=ol%C3%A1"))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "7:xyz:a,b:olá");
}

#[route(
    POST,
    "/raw",
    "surface.raw",
    handler = raw,
    auth = public,
    effect = mutating
)]
#[derive(Deserialize)]
struct Raw;

async fn raw(ctx: Ctx<Raw>) -> RouteResult {
    let bytes = ctx.bytes().await?;
    Ok(response::text(String::from_utf8_lossy(&bytes).into_owned()))
}

#[tokio::test]
async fn raw_bytes_reads_body_without_axum() {
    let app = scope! {
        state: (),
        with: [with_canonical_origin("https://example.com")],
        routes: [Raw],
    }
    .finish()
    .expect("app");
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/raw")
                .header("origin", "https://example.com")
                .body(Body::from("raw-body"))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "raw-body");
}

#[cfg(feature = "multipart")]
mod multipart_consumer {
    use router_auy::multipart::{
        FromMultipart, MultipartFuture, MultipartStream, decode, field_error,
    };

    use super::*;

    #[derive(Deserialize)]
    struct Upload {
        title: String,
    }

    impl FromMultipart for Upload {
        #[expect(
            clippy::excessive_nesting,
            reason = "loop de campos do formulário é sequencial"
        )]
        fn from_multipart(mut stream: MultipartStream) -> MultipartFuture<Self> {
            Box::pin(async move {
                let mut title = String::new();
                while let Some(field) = stream.next_field().await.map_err(field_error)? {
                    if field.name() == Some("title") {
                        title = field.text().await.map_err(field_error)?;
                    }
                }
                Ok(Self { title })
            })
        }
    }

    #[route(
        POST,
        "/multipart",
        "surface.multipart",
        handler = upload,
        body = Upload,
        body_decoder = decode::<Upload>,
        auth = public,
        effect = mutating
    )]
    #[derive(Deserialize)]
    struct UploadRoute;

    #[allow(
        clippy::unused_async,
        reason = "handler assíncrono exigido pela macro de rota"
    )]
    async fn upload(ctx: Ctx<UploadRoute>) -> RouteResult {
        let upload = ctx
            .decoded_body()
            .ok_or(RouteError::InvalidRequest { reason: "upload" })?;
        Ok(response::text(upload.title.clone()))
    }

    #[tokio::test]
    async fn multipart_form_data_uses_router_surface() {
        let app = scope! {
            state: (),
            with: [with_canonical_origin("https://example.com")],
            routes: [UploadRoute],
        }
        .finish()
        .expect("app");
        let boundary = "----router-auy-consumer";
        let payload = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nAta\r\n--{boundary}--\r\n"
        );
        let response = app
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/multipart")
                    .header("origin", "https://example.com")
                    .header(
                        "content-type",
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(payload))
                    .expect("request"),
            )
            .await
            .expect("response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(body_text(response).await, "Ata");
    }
}
