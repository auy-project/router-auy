//! Origem canônica normalizada e redirecionamento `308` derivados do boot.

#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]

use super::{Authority, HeaderValue, Request, Response, StatusCode, header};
use std::net::IpAddr;
use std::sync::Arc;

/// Origem canônica já validada, normalizada e dona do próprio texto.
#[derive(Clone, Debug)]
pub struct CanonicalOrigin {
    scheme: Box<str>,
    host: Box<str>,
    port: Option<u16>,
    location: Arc<str>,
}

impl CanonicalOrigin {
    /// Valida e normaliza a origem uma única vez: esquema/host minúsculos, sem porta default.
    pub(crate) fn parse(origin: &str) -> Option<Self> {
        let (scheme, authority) = canonical_parts(origin)?;
        let scheme = scheme.to_ascii_lowercase();
        let default = default_port(&scheme);
        let (host, port) = split_host_port(authority, default)?;
        let valid = match scheme.as_str() {
            "https" => true,
            "http" => {
                host.eq_ignore_ascii_case("localhost")
                    || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
            }
            _ => false,
        };
        if !valid {
            return None;
        }
        let host = host
            .parse::<IpAddr>()
            .map_or_else(|_| host.to_ascii_lowercase(), |ip| ip.to_string());
        let mut location =
            String::with_capacity(scheme.len().saturating_add(host.len()).saturating_add(8));
        location.push_str(&scheme);
        location.push_str("://");
        location.push_str(&host);
        if let Some(port) = port {
            location.push(':');
            location.push_str(&port.to_string());
        }
        Some(Self {
            scheme: scheme.into_boxed_str(),
            host: host.into_boxed_str(),
            port,
            location: Arc::from(location),
        })
    }

    /// Texto canônico normalizado.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        &self.location
    }

    fn matches(&self, actual: &str) -> bool {
        let Some(default) = default_port(&self.scheme) else {
            return false;
        };
        let Some((host, port)) = split_host_port(actual, Some(default)) else {
            return false;
        };
        host_eq(&self.host, host) && self.port == port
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
                redirect_location(origin.as_str(), request.uri().path(), request.uri().query());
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
