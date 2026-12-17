//! Autoridade por requisição: decisão, CSRF, origem, IP e rate limit.
//!
//! Nenhum controle aqui concede permissão. Origem, IP e rate limit restringem;
//! a decisão autoriza; o destino confirma.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use hmac::{Hmac, Mac};
use http::{HeaderMap, Method};
use ipnet::IpNet;
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::contract::OperationId;
use crate::error::RouteError;
use crate::policy::cookie_value;

type HmacSha256 = Hmac<Sha256>;

/// Contexto entregue ao autorizador.
pub struct AuthContext<'a> {
    /// Operação.
    pub operation: OperationId,
    /// Método.
    pub method: &'a Method,
    /// Path.
    pub path: &'a str,
    /// Headers.
    pub headers: &'a HeaderMap,
    /// IP derivado de cadeia confiável.
    pub client_ip: Option<IpAddr>,
}

/// Porta de autorização. `auth-auy` a implementa no root.
pub trait Authorizer: Send + Sync {
    /// Autoriza ou nega.
    fn authorize(&self, context: &AuthContext<'_>) -> Result<(), RouteError>;
}

/// Prova de que a decisão aconteceu. Só o adaptador emite.
#[derive(Clone, Copy, Debug)]
pub struct Grant {
    #[allow(dead_code, reason = "campo selado: a existência do tipo é a prova")]
    private: (),
}

#[cfg(feature = "axum-adapter")]
impl Grant {
    pub(crate) const fn new() -> Self {
        Self { private: () }
    }
}

/// Configuração de CSRF por double-submit assinado.
#[derive(Clone)]
pub struct CsrfConfig {
    secret: Arc<[u8]>,
    cookie: &'static str,
    header: &'static str,
    session_cookie: &'static str,
}

impl CsrfConfig {
    /// Cria a configuração. O segredo vem do root, nunca do request.
    #[must_use]
    pub fn new(secret: impl Into<Vec<u8>>, session_cookie: &'static str) -> Self {
        Self {
            secret: Arc::from(secret.into()),
            cookie: "__Host-csrf",
            header: "x-csrf-token",
            session_cookie,
        }
    }

    /// Nome do cookie CSRF.
    #[must_use]
    pub const fn cookie_name(&self) -> &'static str {
        self.cookie
    }

    /// Sobrescreve os nomes de cookie e header.
    ///
    /// Existe para o composition root alinhar o que o formulário SSR emite com o
    /// que o adaptador valida; o prefixo `__Host-` continua obrigatório.
    #[must_use]
    pub const fn with_names(mut self, cookie: &'static str, header: &'static str) -> Self {
        self.cookie = cookie;
        self.header = header;
        self
    }

    /// Nome do header CSRF.
    #[must_use]
    pub const fn header_name(&self) -> &'static str {
        self.header
    }

    /// Token ligado à sessão.
    pub fn token(&self, session: &str) -> Result<String, RouteError> {
        let mut mac =
            HmacSha256::new_from_slice(&self.secret).map_err(|_| RouteError::UnsafeManifest {
                reason: "chave HMAC inválida",
            })?;
        mac.update(session.as_bytes());
        Ok(hex::encode(mac.finalize().into_bytes()))
    }

    /// Valida presença, double-submit, vínculo com a sessão e tempo constante.
    pub fn validate(&self, headers: &HeaderMap) -> Result<(), RouteError> {
        let session =
            cookie_value(headers, self.session_cookie).ok_or(RouteError::Unauthenticated)?;
        let cookie_token = cookie_value(headers, self.cookie).ok_or(RouteError::CsrfInvalid)?;
        let presented = headers
            .get(self.header)
            .and_then(|value| value.to_str().ok())
            .ok_or(RouteError::CsrfInvalid)?;
        if !bool::from(cookie_token.as_bytes().ct_eq(presented.as_bytes())) {
            return Err(RouteError::CsrfInvalid);
        }
        let expected = self.token(session)?;
        if bool::from(expected.as_bytes().ct_eq(presented.as_bytes())) {
            Ok(())
        } else {
            Err(RouteError::CsrfInvalid)
        }
    }

    /// Valida segredo e escopo do cookie no boot.
    pub fn validate_config(&self) -> Result<(), RouteError> {
        if self.secret.len() < 32 {
            return Err(RouteError::UnsafeManifest {
                reason: "segredo CSRF curto",
            });
        }
        if !self.session_cookie.starts_with("__Host-") {
            return Err(RouteError::UnsafeManifest {
                reason: "cookie de sessão CSRF exige __Host-",
            });
        }
        if !self.cookie.starts_with("__Host-") {
            return Err(RouteError::UnsafeManifest {
                reason: "cookie CSRF exige __Host-",
            });
        }
        if self.header.is_empty()
            || !self
                .header
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(RouteError::UnsafeManifest {
                reason: "header CSRF precisa ser token minúsculo",
            });
        }
        Ok(())
    }
}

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
        Ok(Self {
            allow: parse_nets(policy.allow)?,
            deny: parse_nets(policy.deny)?,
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
        Ok(Self {
            nets: parse_nets(values)?,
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
/// Percorre `X-Forwarded-For` da direita para a esquerda sem alocar: o hop mais à
/// direita é o vizinho mais próximo, e só um hop de proxy confiável autoriza
/// olhar o anterior. Valor não parseável encerra a caminhada no IP já provado.
#[must_use]
pub fn client_ip(
    peer: Option<SocketAddr>,
    headers: &HeaderMap,
    trusted: &TrustedProxies,
) -> Option<IpAddr> {
    let mut current = peer?.ip();
    if !trusted.contains(current) {
        return Some(current);
    }
    for value in headers.get_all("x-forwarded-for").iter().rev() {
        let Ok(text) = value.to_str() else {
            return Some(current);
        };
        for hop in text.rsplit(',').map(str::trim) {
            if !trusted.contains(current) {
                return Some(current);
            }
            let Ok(hop) = hop.parse::<IpAddr>() else {
                return Some(current);
            };
            current = hop;
        }
    }
    Some(current)
}

/// Pedido de decisão sobre um efeito consequente.
///
/// Carrega o que o adaptador sabe: operação, método, path, IP derivado e o id de
/// confirmação apresentado pelo chamador. Não carrega o corpo nem a identidade:
/// o ledger consulta o que precisar por conta própria.
pub struct EffectRequest<'a> {
    /// Operação dona do efeito.
    pub operation: OperationId,
    /// Método HTTP.
    pub method: &'a Method,
    /// Path da requisição.
    pub path: &'a str,
    /// IP derivado da cadeia confiável.
    pub client_ip: Option<IpAddr>,
    /// Id de confirmação apresentado, quando houver.
    pub confirmation: Option<&'a str>,
}

/// Decisão do ledger sobre um efeito consequente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectDecision {
    /// Efeito liberado para este pedido.
    Confirmed,
    /// Falta confirmação humana: o diff nomeado volta para o chamador.
    Pending {
        /// Id que o humano deve confirmar.
        id: String,
        /// Diff nomeado, já redigido pelo ledger.
        diff: String,
    },
    /// Efeito negado.
    Denied,
}

/// Porta do ledger de confirmação.
///
/// O adaptador só chama; quem concede é o ledger do root, nunca o agente que
/// propôs o efeito. Retomada idempotente e vínculo com a identidade são
/// responsabilidade da implementação.
pub trait ConfirmationLedger: Send + Sync {
    /// Decide o pedido.
    ///
    /// # Errors
    ///
    /// Devolve erro estruturado quando o ledger não consegue decidir.
    fn decide(&self, request: &EffectRequest<'_>) -> Result<EffectDecision, RouteError>;
}

/// Política de rate limit declarada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateLimitPolicy {
    /// Rajada.
    pub burst: u32,
    /// Reposição por segundo.
    pub per_second: u32,
    /// Espera sugerida no `Retry-After` de `429`, quando declarada.
    ///
    /// `None` não inventa valor: o header só existe se a política o declarar.
    pub retry_after: Option<Duration>,
}

impl RateLimitPolicy {
    /// Constrói a política.
    #[must_use]
    pub const fn new(burst: u32, per_second: u32) -> Self {
        Self {
            burst,
            per_second,
            retry_after: None,
        }
    }

    /// Declara a espera sugerida no `Retry-After`.
    #[must_use]
    pub const fn with_retry_after(mut self, retry_after: Duration) -> Self {
        self.retry_after = Some(retry_after);
        self
    }
}

/// Chave de rate limit. Não é identidade.
pub struct RateKey<'a> {
    /// Operação.
    pub operation: OperationId,
    /// IP derivado.
    pub client_ip: Option<IpAddr>,
    /// Sujeito, quando já houver.
    pub subject: Option<&'a str>,
}

/// Porta de rate limit. A implementação vive no adaptador.
pub trait RateLimiter: Send + Sync {
    /// Consome uma unidade ou nega.
    fn check(&self, key: &RateKey<'_>, policy: RateLimitPolicy) -> Result<(), RouteError>;
}

/// Porta de nonce para CSP.
pub trait NonceSource: Send + Sync {
    /// Nonce novo por resposta.
    fn nonce(&self) -> Result<String, RouteError>;
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use http::HeaderValue;

    use super::*;

    #[test]
    fn csrf_token_is_bound_to_session() {
        let config = CsrfConfig::new(b"secret".to_vec(), "__Host-session");
        let first = config.token("session-a").expect("token");
        let second = config.token("session-b").expect("token");
        assert_ne!(first, second);
    }

    #[test]
    fn csrf_names_are_configurable_but_prefixed() {
        let config = CsrfConfig::new(
            b"0123456789abcdef0123456789abcdef".to_vec(),
            "__Host-session",
        )
        .with_names("__Host-form-token", "x-form-token");
        assert!(config.validate_config().is_ok());
        let bad = CsrfConfig::new(
            b"0123456789abcdef0123456789abcdef".to_vec(),
            "__Host-session",
        )
        .with_names("csrf", "x-csrf");
        assert!(bad.validate_config().is_err());
    }

    #[test]
    fn csrf_validation_rejects_missing_token() {
        let config = CsrfConfig::new(b"secret".to_vec(), "__Host-session");
        let mut headers = HeaderMap::new();
        headers.insert(
            http::header::COOKIE,
            HeaderValue::from_static("__Host-session=abc"),
        );
        assert!(matches!(
            config.validate(&headers),
            Err(RouteError::CsrfInvalid)
        ));
    }

    #[test]
    fn untrusted_forwarded_for_is_ignored() {
        let peer = SocketAddr::from((Ipv4Addr::new(10, 0, 0, 1), 1234));
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", HeaderValue::from_static("203.0.113.9"));
        let trusted = TrustedProxies::default();
        assert_eq!(
            client_ip(Some(peer), &headers, &trusted),
            Some(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)))
        );
    }

    #[test]
    fn trusted_chain_is_walked_right_to_left() {
        let peer = SocketAddr::from((Ipv4Addr::new(10, 0, 0, 1), 1234));
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("198.51.100.7, 203.0.113.9"),
        );
        let trusted = TrustedProxies::parse(&["10.0.0.0/8", "203.0.113.0/24"]).expect("cidrs");
        assert_eq!(
            client_ip(Some(peer), &headers, &trusted),
            Some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7)))
        );
    }

    #[test]
    fn ip_policy_denies_before_allowing() {
        let policy =
            IpPolicySet::parse(IpPolicy::allow(&["10.0.0.0/8"]).with_deny(&["10.1.0.0/16"]))
                .expect("policy");
        assert!(policy.allows(IpAddr::V4(Ipv4Addr::new(10, 2, 0, 1))));
        assert!(!policy.allows(IpAddr::V4(Ipv4Addr::new(10, 1, 0, 1))));
        assert!(!policy.allows(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))));
    }
}

#[cfg(all(test, feature = "axum-adapter"))]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "teste incluído fora do test target"
)]
mod integration {
    //! Prova de ponta a ponta: origem e CSRF são checados antes do handler.
    include!("authority.test.rs");
}
