#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::{
    Authority, HeaderMap, HeaderName, HeaderValue, IpAddr, LazyLock, Method, OriginPolicy, Request,
    Response, SecurityValues, StatusCode, auy_trace, header, revalidated_response,
};
use crate::contract::CrossOriginResourcePolicy;

/// Baseline imutável do adaptador: vale para erros, redirects, assets e `304`.
pub const BASELINE_HEADERS: [(HeaderName, HeaderValue); 2] = [
    (
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    ),
    (
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    ),
];

/// Headers canônicos usados quando a resposta não conhece a configuração do app.
pub fn baseline() -> &'static SecurityValues {
    static FALLBACK: LazyLock<SecurityValues> =
        LazyLock::new(|| crate::policy::SecurityHeaders::MODERN.to_headers(None));
    &FALLBACK
}

/// Detecta documento pela representação real, não pelo tipo declarado na rota.
pub fn is_document(response: &Response) -> bool {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|value| value.as_bytes().starts_with(b"text/html"))
}

/// Ponto de saída de resposta: desafio `401`, baseline e headers de segurança.
pub fn with_canonical_security(
    response: Response,
    security: Option<&SecurityValues>,
    challenge: Option<&'static str>,
) -> Response {
    with_security(response, security, challenge, BaselineState::Needed)
}

/// Caminho de sucesso: `ResponsePolicy::apply` já escreveu o baseline da rota.
///
/// `corp` é o override declarado na operação; é aplicado depois do default do
/// app para que a política da rota vença, inclusive quando o handler tentou
/// escrever outro valor.
pub fn with_applied_security(
    response: Response,
    security: Option<&SecurityValues>,
    challenge: Option<&'static str>,
    corp: Option<CrossOriginResourcePolicy>,
) -> Response {
    let mut response = with_security(response, security, challenge, BaselineState::Applied);
    if let Some(corp) = corp {
        response.headers_mut().insert(
            HeaderName::from_static("cross-origin-resource-policy"),
            HeaderValue::from_static(corp.as_str()),
        );
    }
    response
}

pub fn with_security(
    mut response: Response,
    security: Option<&SecurityValues>,
    challenge: Option<&'static str>,
    baseline_state: BaselineState,
) -> Response {
    if response.status() == StatusCode::UNAUTHORIZED
        && let Some(challenge) = challenge
    {
        response
            .headers_mut()
            .entry(header::WWW_AUTHENTICATE)
            .or_insert(HeaderValue::from_static(challenge));
    }
    #[expect(
        clippy::option_if_let_else,
        reason = "map_or_else exigiria 'static no borrow de security"
    )]
    let values = match security {
        Some(values) => values,
        None => baseline(),
    };
    apply_security_headers(
        values,
        is_document(&response),
        &mut response,
        baseline_state,
    );
    response
}

/// Se o baseline da rota já foi escrito por `ResponsePolicy::apply`.
#[derive(Clone, Copy)]
pub enum BaselineState {
    Needed,
    Applied,
}

/// Headers de segurança são propriedade do adaptador: `insert`, nunca `or_insert`.
///
/// O handler conserva os headers livres que definiu; não pode enfraquecer CORP,
/// COOP, HSTS nem Permissions-Policy.
pub fn apply_security_headers(
    values: &SecurityValues,
    document: bool,
    response: &mut Response,
    baseline_state: BaselineState,
) {
    if matches!(baseline_state, BaselineState::Applied) {
        return apply_policy_only(values, document, response);
    }
    let target = response.headers_mut();
    for (name, value) in BASELINE_HEADERS {
        target.insert(name, value);
    }
    apply_policy_only(values, document, response);
}

pub fn apply_policy_only(values: &SecurityValues, document: bool, response: &mut Response) {
    let target = response.headers_mut();
    for (name, value) in values.always() {
        target.insert(name.clone(), value.clone());
    }
    if document {
        for (name, value) in values.documents() {
            target.insert(name.clone(), value.clone());
        }
    }
}

/// Path fixo do service worker: mudar quebra o registro no navegador.
pub const SERVICE_WORKER_PATH: &str = "/sw.js";

/// Cache do service worker: revalidação curta, nunca `immutable`.
pub const WORKER_CACHE: HeaderValue = HeaderValue::from_static("no-cache");

/// Resposta revalidável: `ETag` do conteúdo, `HEAD` sem corpo, sem `Range`.
pub fn serve_revalidated(
    asset: &crate::asset::Asset,
    method: &Method,
    headers: &HeaderMap,
    cache: HeaderValue,
) -> Response {
    auy_trace!(internal, "route", "route.special.serve", {
        revalidated_response(asset, method, headers, &cache)
    })
}

/// `OPTIONS` automático: `204` com `Allow` completo e CORS só para origem declarada.
pub fn preflight(
    request: &Request,
    methods: &[Method],
    origins: &[OriginPolicy],
    security: &SecurityValues,
) -> Response {
    let allow = allow_value(methods);
    let requested_method = request
        .headers()
        .get(header::ACCESS_CONTROL_REQUEST_METHOD)
        .and_then(|value| value.to_str().ok())
        .map(str::trim);
    let method_allowed = cors_method_allowed(Some(methods), requested_method);
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());
    let allowed_origin = origin.filter(|origin| origins.iter().any(|policy| policy.allows(origin)));
    let headers_allowed =
        allowed_origin.is_none_or(|origin| requested_headers_allowed(request, origins, origin));
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::NO_CONTENT;
    {
        let headers = response.headers_mut();
        if let Ok(value) = HeaderValue::from_str(&allow) {
            headers.insert(header::ALLOW, value);
        }
        append_vary(headers, "Origin");
        if request
            .headers()
            .contains_key(header::ACCESS_CONTROL_REQUEST_METHOD)
        {
            append_vary(headers, "Access-Control-Request-Method");
        }
        if request
            .headers()
            .contains_key(header::ACCESS_CONTROL_REQUEST_HEADERS)
        {
            append_vary(headers, "Access-Control-Request-Headers");
        }
        if method_allowed
            && headers_allowed
            && let Some(origin) = allowed_origin
        {
            if let Ok(value) = HeaderValue::from_str(origin) {
                headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
            }
            if let Ok(value) = HeaderValue::from_str(&allow) {
                headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, value);
            }
            if let Some(value) = allowed_headers_value(origins, origin) {
                headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, value);
            }
            headers.insert(
                header::ACCESS_CONTROL_MAX_AGE,
                HeaderValue::from_static("600"),
            );
        }
    }
    with_canonical_security(response, Some(security), None)
}

fn requested_headers_allowed(request: &Request, origins: &[OriginPolicy], origin: &str) -> bool {
    let Some(value) = request
        .headers()
        .get(header::ACCESS_CONTROL_REQUEST_HEADERS)
    else {
        return true;
    };
    let Ok(text) = value.to_str() else {
        return false;
    };
    text.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .all(|name| {
            origins
                .iter()
                .filter(|policy| policy.allows(origin))
                .flat_map(|policy| policy.allowed_headers().iter().copied())
                .any(|allowed| allowed.eq_ignore_ascii_case(name))
        })
}

fn allowed_headers_value(origins: &[OriginPolicy], origin: &str) -> Option<HeaderValue> {
    let mut allowed: Vec<&str> = Vec::new();
    for policy in origins.iter().filter(|policy| policy.allows(origin)) {
        for name in policy.allowed_headers() {
            if !allowed.iter().any(|seen| seen.eq_ignore_ascii_case(name)) {
                allowed.push(name);
            }
        }
    }
    if allowed.is_empty() {
        return None;
    }
    HeaderValue::from_str(&allowed.join(", ")).ok()
}

/// Origem canônica já validada e parseada no boot.
#[derive(Clone, Copy, Debug)]
pub struct CanonicalOrigin {
    scheme: &'static str,
    host: &'static str,
    port: Option<u16>,
    location: &'static str,
}

impl CanonicalOrigin {
    pub fn parse(origin: &'static str) -> Option<Self> {
        let (scheme, authority) = canonical_parts(origin)?;
        let default = default_port(scheme);
        let (host, port) = split_host_port(authority, default)?;
        let valid = match scheme {
            "https" => true,
            "http" => {
                host.eq_ignore_ascii_case("localhost")
                    || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
            }
            _ => false,
        };
        valid.then_some(Self {
            scheme,
            host,
            port,
            location: origin,
        })
    }

    fn matches(&self, actual: &str) -> bool {
        let Some(default) = default_port(self.scheme) else {
            return false;
        };
        let Some((host, port)) = split_host_port(actual, Some(default)) else {
            return false;
        };
        host_eq(self.host, host) && self.port == port
    }
}

/// `308` para a variante canônica do path e, quando pedido, da origem.
pub fn canonical_redirect(
    request: &Request,
    matcher: &matchit::Router<()>,
    canonical: Option<&CanonicalOrigin>,
) -> Option<Response> {
    if let Some(origin) = canonical {
        let actual = request
            .uri()
            .authority()
            .map(Authority::as_str)
            .or_else(|| {
                request
                    .headers()
                    .get(header::HOST)
                    .and_then(|value| value.to_str().ok())
            });
        if actual.is_some_and(|actual| !origin.matches(actual)) {
            let location =
                redirect_location(origin.location, request.uri().path(), request.uri().query());
            return Some(redirect_response(location));
        }
    }
    let path = request.uri().path();
    if path == "/" {
        return None;
    }
    let alternate = match path.strip_suffix('/') {
        Some(trimmed) if !trimmed.is_empty() && !trimmed.ends_with('/') => trimmed.to_owned(),
        Some(_) => return None,
        None => {
            let mut value = String::with_capacity(path.len().saturating_add(1));
            value.push_str(path);
            value.push('/');
            value
        }
    };
    if matcher.at(path).is_ok() || matcher.at(&alternate).is_err() {
        return None;
    }
    let location = redirect_location(&alternate, "", request.uri().query());
    Some(redirect_response(location))
}

pub fn canonical_parts(origin: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = origin.split_once("://")?;
    if rest.is_empty() || rest.contains(['/', '?', '#']) {
        return None;
    }
    Some((scheme, rest))
}

pub fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    }
}

pub fn split_host_port(value: &str, default: Option<u16>) -> Option<(&str, Option<u16>)> {
    let value = value.trim();
    if value.is_empty() || value.contains('@') {
        return None;
    }
    let (host, port) = if let Some(rest) = value.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after {
            "" => None,
            after => Some(after.strip_prefix(':')?),
        };
        (host, port)
    } else if let Some((host, port)) = value.rsplit_once(':') {
        if host.contains(':') {
            return None;
        }
        (host, Some(port))
    } else {
        (value, None)
    };
    if host.is_empty() {
        return None;
    }
    let port = match port {
        Some(port) => Some(port.parse::<u16>().ok()?),
        None => None,
    };
    Some((host, port.filter(|port| Some(*port) != default)))
}

pub fn host_eq(left: &str, right: &str) -> bool {
    match (left.parse::<IpAddr>(), right.parse::<IpAddr>()) {
        (Ok(left), Ok(right)) => left == right,
        _ => left.eq_ignore_ascii_case(right),
    }
}

/// Uma única alocação para `prefix + path + ?query`.
pub fn redirect_location(prefix: &str, path: &str, query: Option<&str>) -> String {
    let mut location = String::with_capacity(
        prefix
            .len()
            .saturating_add(path.len())
            .saturating_add(query.map_or(0, |value| value.len().saturating_add(1))),
    );
    location.push_str(prefix);
    location.push_str(path);
    if let Some(query) = query {
        location.push('?');
        location.push_str(query);
    }
    location
}

/// `308` para uma localização já validada.
pub fn redirect_response(location: String) -> Response {
    let mut response = Response::new(axum::body::Body::empty());
    *response.status_mut() = StatusCode::PERMANENT_REDIRECT;
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}

/// `as` do `Link: rel=preload` derivado da extensão do asset.
pub fn preload_as(path: &str) -> &'static str {
    let path = path.split('?').next().unwrap_or(path);
    match path.rsplit('.').next() {
        Some("js" | "mjs") => "script",
        Some("css") => "style",
        Some("png" | "jpg" | "jpeg" | "webp" | "avif" | "gif") => "image",
        Some("woff" | "woff2") => "font",
        _ => "fetch",
    }
}

/// Valor de `Allow` na ordem canônica, com `HEAD` junto de `GET`.
pub fn allow_value(methods: &[Method]) -> String {
    let mut names: Vec<&str> = Vec::with_capacity(methods.len().saturating_add(3));
    for method in methods {
        names.push(method.as_str());
        if *method == Method::GET {
            names.push("HEAD");
        }
    }
    // `OPTIONS` é respondido automaticamente quando a rota não o declara.
    if !names.contains(&"OPTIONS") {
        names.push("OPTIONS");
    }
    names.sort_unstable();
    names.dedup();
    names.join(", ")
}

/// `Access-Control-Request-Method` só recebe grant quando registrado no path.
pub fn cors_method_allowed(methods: Option<&[Method]>, requested: Option<&str>) -> bool {
    match (requested, methods) {
        (None, _) | (_, None) => true,
        (Some(requested), Some(methods)) => {
            methods.iter().any(|method| method.as_str() == requested)
        }
    }
}
/// Acrescenta um token a `Vary` sem duplicar o que já está declarado.
pub fn append_vary(headers: &mut HeaderMap, token: &str) {
    let already = headers.get_all(header::VARY).iter().any(|value| {
        value.to_str().is_ok_and(|text| {
            text.split(',')
                .any(|item| item.trim().eq_ignore_ascii_case(token))
        })
    });
    if already {
        return;
    }
    match headers
        .get(header::VARY)
        .and_then(|value| value.to_str().ok())
    {
        Some(current) => {
            if let Ok(value) = HeaderValue::from_str(&format!("{current}, {token}")) {
                headers.insert(header::VARY, value);
            }
        }
        None => {
            if let Ok(value) = HeaderValue::from_str(token) {
                headers.insert(header::VARY, value);
            }
        }
    }
}
