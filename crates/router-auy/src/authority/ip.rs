//! Política de IP e derivação do IP do cliente a partir de cadeias confiáveis.

use std::net::{IpAddr, SocketAddr};

use commons_auy::auy_trace_result;
use http::HeaderMap;
use ipnet::IpNet;

use crate::error::RouteError;

/// Política de IP declarada no contrato.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IpPolicy {
    allow: &'static [&'static str],
    deny: &'static [&'static str],
}

impl IpPolicy {
    /// Sem restrição.
    pub const ANY: Self = Self {
        allow: &[],
        deny: &[],
    };

    /// Allowlist: só as redes listadas passam.
    #[must_use]
    pub const fn allow(nets: &'static [&'static str]) -> Self {
        Self {
            allow: nets,
            deny: &[],
        }
    }

    /// Denylist adicional.
    #[must_use]
    pub const fn with_deny(mut self, nets: &'static [&'static str]) -> Self {
        self.deny = nets;
        self
    }

    /// Redes permitidas.
    #[must_use]
    pub const fn allowed(self) -> &'static [&'static str] {
        self.allow
    }

    /// Redes negadas.
    #[must_use]
    pub const fn denied(self) -> &'static [&'static str] {
        self.deny
    }
}

/// Política de IP já parseada.
#[derive(Clone, Debug, Default)]
pub struct IpPolicySet {
    allow: Box<[IpNet]>,
    deny: Box<[IpNet]>,
}

impl IpPolicySet {
    /// Valida e parseia CIDRs no boot.
    pub fn parse(policy: IpPolicy) -> Result<Self, RouteError> {
        auy_trace_result!(public, "route", "route.authority.ip_policy.parse", {
            Ok(Self {
                allow: parse_nets(policy.allow)?,
                deny: parse_nets(policy.deny)?,
            })
        })
    }

    /// Se o IP passa pela política.
    #[must_use]
    pub fn allows(&self, ip: IpAddr) -> bool {
        if self.deny.iter().any(|net| net.contains(&ip)) {
            return false;
        }
        self.allow.is_empty() || self.allow.iter().any(|net| net.contains(&ip))
    }

    /// Se não há restrição.
    #[must_use]
    pub fn is_unrestricted(&self) -> bool {
        self.allow.is_empty() && self.deny.is_empty()
    }
}

fn parse_nets(values: &[&str]) -> Result<Box<[IpNet]>, RouteError> {
    values
        .iter()
        .map(|value| {
            value
                .parse::<IpNet>()
                .map_err(|_| RouteError::UnsafeManifest {
                    reason: "CIDR inválido",
                })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Vec::into_boxed_slice)
}

/// Proxies autorizados a informar o IP do cliente.
#[derive(Clone, Debug, Default)]
pub struct TrustedProxies {
    nets: Box<[IpNet]>,
}

impl TrustedProxies {
    /// Valida CIDRs no boot.
    pub fn parse(values: &[&str]) -> Result<Self, RouteError> {
        auy_trace_result!(public, "route", "route.authority.trusted_proxies.parse", {
            Ok(Self {
                nets: parse_nets(values)?,
            })
        })
    }

    /// Se o IP é de um proxy confiável.
    #[must_use]
    pub fn contains(&self, ip: IpAddr) -> bool {
        self.nets.iter().any(|net| net.contains(&ip))
    }
}

/// IP do cliente: peer, ou caminhada à direita na cadeia confiável.
///
/// `Forwarded` (RFC 7239) tem precedência sobre o legado `X-Forwarded-For`:
/// ambas são percorridas da direita para a esquerda, e só um hop confiável
/// autoriza olhar o anterior. `by`, `proto`, `host`, `secret`, `unknown` e
/// identificadores obfuscados nunca são usados como IP. Nenhum valor
/// non parseável avança a caminhada: o último IP provado é devolvido.
#[must_use]
pub fn client_ip(
    peer: Option<SocketAddr>,
    headers: &HeaderMap,
    trusted: &TrustedProxies,
) -> Option<IpAddr> {
    let current = peer?.ip();
    if !trusted.contains(current) {
        return Some(current);
    }
    forwarded_chain(current, headers, trusted)
        .or_else(|| forwarded_for_chain(current, headers, trusted))
}

/// Cadeia `Forwarded`, quando o header está presente.
fn forwarded_chain(
    current: IpAddr,
    headers: &HeaderMap,
    trusted: &TrustedProxies,
) -> Option<IpAddr> {
    let mut current = current;
    let mut present = false;
    for value in headers.get_all("forwarded").iter().rev() {
        let Ok(text) = value.to_str() else {
            return Some(current);
        };
        present = true;
        for element in text.split(',').rev() {
            let Some(node) = forwarded_for(element) else {
                return Some(current);
            };
            if !trusted.contains(node) {
                return Some(node);
            }
            current = node;
        }
    }
    present.then_some(current)
}

/// `for=` de um elemento `Forwarded`; ignora os outros parâmetros.
fn forwarded_for(element: &str) -> Option<IpAddr> {
    for parameter in element.split(';') {
        let Some((key, value)) = parameter.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("for") {
            return forwarded_node(value);
        }
    }
    None
}

/// Node RFC 7239: IP simples, entre aspas ou IPv6 entre colchetes com porta.
fn forwarded_node(raw: &str) -> Option<IpAddr> {
    let token = raw.trim();
    if token.is_empty() || token.starts_with('_') || token.contains('\\') {
        return None;
    }
    let token = if token.starts_with('"') {
        token.strip_prefix('"')?.strip_suffix('"')?
    } else {
        token
    };
    if token.eq_ignore_ascii_case("unknown") {
        return None;
    }
    if let Some((host, _port)) = token
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
    {
        return host.parse().ok();
    }
    if let Ok(ip) = token.parse::<IpAddr>() {
        return Some(ip);
    }
    let (host, port) = token.rsplit_once(':')?;
    port.chars()
        .all(|digit| digit.is_ascii_digit())
        .then(|| host.parse().ok())?
}

/// Legado `X-Forwarded-For`, mantido para proxies que ainda não emitem `Forwarded`.
fn forwarded_for_chain(
    current: IpAddr,
    headers: &HeaderMap,
    trusted: &TrustedProxies,
) -> Option<IpAddr> {
    let mut current = current;
    for value in headers.get_all("x-forwarded-for").iter().rev() {
        let Ok(text) = value.to_str() else {
            return Some(current);
        };
        for hop in text.rsplit(',').map(str::trim) {
            let Ok(hop) = hop.parse::<IpAddr>() else {
                return Some(current);
            };
            current = hop;
            if !trusted.contains(current) {
                return Some(current);
            }
        }
    }
    None
}
