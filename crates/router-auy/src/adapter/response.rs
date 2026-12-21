#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::*;
use http_body_util::BodyExt as _;
impl IntoResponse for RouteError {
    fn into_response(self) -> Response {
        let retry_after = match &self {
            Self::LimitExceeded { retry_after, .. } => *retry_after,
            _ => None,
        };
        let status = self.status();
        let envelope = self.http_envelope();
        let mut response = (status, Json(envelope)).into_response();
        if let Some(retry_after) = retry_after
            && let Ok(value) = HeaderValue::from_str(&retry_after.as_secs().max(1).to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        with_canonical_security(response, None, None)
    }
}

/// Baseline de segurança e política: o consumidor não pode alterá-lo por default.
pub const PROTECTED_RESPONSE_HEADERS: &[&str] = &[
    "x-content-type-options",
    "referrer-policy",
    "x-frame-options",
    "content-security-policy",
    "content-security-policy-report-only",
    "cross-origin-resource-policy",
    "cross-origin-opener-policy",
    "cross-origin-embedder-policy",
    "strict-transport-security",
    "permissions-policy",
];

pub type ValidatedResponseHeaders = Arc<[(HeaderName, HeaderValue)]>;

/// Valida pares declarados no boot; nenhuma conversão acontece por requisição.
pub fn validate_response_headers(
    pairs: &[(&'static str, &'static str)],
) -> Result<ValidatedResponseHeaders, RouteError> {
    pairs
        .iter()
        .map(|(name, value)| {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            {
                return Err(RouteError::UnsafeManifest {
                    reason: "nome de header global inválido",
                });
            }
            if PROTECTED_RESPONSE_HEADERS
                .iter()
                .any(|protected| name.eq_ignore_ascii_case(protected))
            {
                return Err(RouteError::UnsafeManifest {
                    reason: "header global tenta alterar o baseline de segurança",
                });
            }
            let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| {
                RouteError::UnsafeManifest {
                    reason: "nome de header global inválido",
                }
            })?;
            let value = HeaderValue::from_str(value).map_err(|_| RouteError::UnsafeManifest {
                reason: "valor de header global inválido",
            })?;
            Ok((name, value))
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|headers| Arc::from(headers.into_boxed_slice()))
}

/// Aplica defaults sem sobrescrever o que a rota, o handler ou a política já emitiu.
pub fn apply_response_headers<B>(
    response: &mut Response<B>,
    defaults: &[(HeaderName, HeaderValue)],
) {
    let headers = response.headers_mut();
    for (name, value) in defaults {
        headers.entry(name.clone()).or_insert(value.clone());
    }
}

/// Marca `Vary: Origin` no redirect canônico quando a rota tem política CORS.
pub fn vary_for_policy<T: ?Sized>(response: &mut Response, policy: Option<&T>) {
    if policy.is_some() {
        append_vary(response.headers_mut(), "Origin");
    }
}

/// Emite CORS e `Vary: Origin` só quando a operação declara origens cross-origin.
pub fn cors_headers(headers: &mut HeaderMap, origins: &[OriginPolicy], origin: Option<&str>) {
    if origins
        .iter()
        .all(|policy| policy.allowed().is_empty() && policy.exposed().is_empty())
    {
        return;
    }
    if let Some(origin) = origin {
        append_cors_for_origin(headers, origins, origin);
    }
    // Vale mesmo sem `Origin`: o cache precisa saber que a resposta varia por ele.
    append_vary(headers, "Origin");
}

pub fn append_cors_for_origin(headers: &mut HeaderMap, origins: &[OriginPolicy], origin: &str) {
    if !origins.iter().any(|policy| policy.allows(origin)) {
        return;
    }
    if let Ok(value) = HeaderValue::from_str(origin) {
        headers
            .entry(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .or_insert(value);
    }
    if origins
        .iter()
        .any(|policy| policy.allows(origin) && policy.credentials())
    {
        headers
            .entry(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .or_insert(HeaderValue::from_static("true"));
    }
    let readable: Vec<_> = origins
        .iter()
        .filter(|policy| policy.allows(origin))
        .flat_map(|policy| policy.readable())
        .copied()
        .collect();
    if !readable.is_empty()
        && let Ok(value) = HeaderValue::from_str(&readable.join(", "))
    {
        headers
            .entry(header::ACCESS_CONTROL_EXPOSE_HEADERS)
            .or_insert(value);
    }
}
/// Lê o corpo dentro do orçamento da operação.
///
/// handler passa a receber o valor já decodificado, sem uma segunda leitura.
pub async fn buffer_limited_body(
    body: axum::body::Body,
    limit: usize,
) -> Result<bytes::Bytes, RouteError> {
    axum::body::to_bytes(body, limit).await.map_err(|error| {
        if error.to_string().contains("length limit exceeded") {
            RouteError::BodyTooLarge
        } else {
            RouteError::InvalidRequest {
                reason: "corpo inválido",
            }
        }
    })
}

/// Tipo de mídia do corpo, sem os parâmetros do `Content-Type`.
pub fn request_media_type(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.split(';').next().unwrap_or(value).trim())
}

/// Decodifica query e corpo declarados uma única vez, antes do handler.
///
/// Os valores entram nas extensões como `Arc<T>`: o handler os lê com
/// `Ctx::decoded_query`/`Ctx::decoded_body`, sem reparsing e sem custo de clone.
pub async fn decode_declared<R: RouteSpec>(
    mut request: Request,
    limit: usize,
) -> Result<Request, RouteError> {
    // O decoder roda antes do layer que injeta `DefaultBodyLimit`; sem isto,
    // extractors como `Multipart` usariam o default de 2 MB do axum.
    DefaultBodyLimit::max(limit).apply(&mut request);
    let (mut parts, body) = request.into_parts();

    if R::DECLARED_QUERY {
        let Query(query) = Query::<R::Query>::from_request_parts(&mut parts, &())
            .await
            .map_err(|_| RouteError::InvalidRequest {
                reason: "query inválida",
            })?;
        parts.extensions.insert(Arc::new(query));
    }
    if !R::DECLARED_BODY {
        return Ok(Request::from_parts(parts, body));
    }

    if let Some(decoder) = R::BODY_DECODER {
        let body: RequestBody = Box::new(body.map_err(|_| RouteError::InvalidRequest {
            reason: "corpo inválido",
        }));
        let value = decoder(parts.clone(), body, limit).await?;
        parts.extensions.insert(Arc::new(value));
        return Ok(Request::from_parts(parts, axum::body::Body::empty()));
    }

    let bytes = buffer_limited_body(body, limit).await?;
    let media = request_media_type(&parts.headers).unwrap_or_default();
    let extraction = Request::from_parts(parts.clone(), axum::body::Body::from(bytes));
    let value = match media {
        "application/json" => {
            let Json(value) = Json::<R::Body>::from_request(extraction, &())
                .await
                .map_err(|rejection| extraction_error("json inválido", rejection))?;
            value
        }
        "application/x-www-form-urlencoded" => {
            let Form(value) = Form::<R::Body>::from_request(extraction, &())
                .await
                .map_err(|rejection| extraction_error("formulário inválido", rejection))?;
            value
        }
        _ => return Err(RouteError::UnsupportedMediaType),
    };
    parts.extensions.insert(Arc::new(value));
    Ok(Request::from_parts(parts, axum::body::Body::empty()))
}
pub fn pre_conditional(
    entry: &RouteEntry,
    request: &Request,
    validator: Option<&ETag>,
) -> Result<(), Response> {
    auy_trace!(internal, "route", "route.conditional.evaluate", {
        match evaluate_conditional(request, entry.policy(), validator) {
            Conditional::NotModified => Err(not_modified(entry, validator)),
            Conditional::PreconditionFailed => Err(RouteError::PreconditionFailed.into_response()),
            Conditional::Proceed => Ok(()),
        }
    })
}

pub fn not_modified(entry: &RouteEntry, validator: Option<&ETag>) -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    if let Err(error) = entry.policy().apply_not_modified(&mut response, validator) {
        return error.into_response();
    }
    response
}

pub fn response_nonce(
    entry: &RouteEntry,
    nonce_source: Option<&Arc<dyn NonceSource>>,
) -> Result<Option<Arc<str>>, Response> {
    auy_trace_result!(internal, "route", "route.authority.nonce", {
        if !entry.policy().handler_cache() {
            if !entry.policy().content_type().starts_with("text/html") {
                return Ok(None);
            }
            let Some(source) = nonce_source else {
                return Err(RouteError::UnsafeManifest {
                    reason: "HTML sem fonte de nonce",
                }
                .into_response());
            };
            return source
                .nonce()
                .map(Some)
                .map_err(IntoResponse::into_response);
        }
        nonce_source.map_or_else(
            || Ok(None),
            |source| {
                source
                    .nonce()
                    .map(Some)
                    .map_err(IntoResponse::into_response)
            },
        )
    })
}

/// Segura o permit até o último frame e aplica o orçamento de eventos.
pub fn bound_response(
    response: Response,
    permit: OwnedSemaphorePermit,
    is_head: bool,
    max_events: u32,
) -> Response {
    let (mut parts, body) = response.into_parts();
    if is_head {
        drop(permit);
        parts.headers.remove(header::TRANSFER_ENCODING);
        return Response::from_parts(parts, axum::body::Body::empty());
    }
    if body.is_end_stream() {
        drop(permit);
        return Response::from_parts(parts, body);
    }
    let body = axum::body::Body::new(PermitBody::new(body, permit, max_events));
    Response::from_parts(parts, body)
}

pub async fn execute<F>(duration: std::time::Duration, future: F) -> Response
where
    F: Future<Output = Response>,
{
    tokio::time::timeout(duration, future)
        .await
        .unwrap_or_else(|_| {
            RouteError::LimitExceeded {
                limit: "duration",
                retry_after: None,
            }
            .into_response()
        })
}

/// Aplica middleware apagado na ordem registrada, com o permit já adquirido.
pub async fn apply_middleware(
    middleware: &[ErasedMiddleware],
    request: &mut Request,
) -> Result<(), RouteError> {
    for apply in middleware {
        apply(request).await?;
    }
    Ok(())
}
