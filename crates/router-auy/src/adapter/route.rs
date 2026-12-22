#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::{
    Arc, AuthContext, AuthRequirement, Authorizer, ClientIp, ConfirmationLedger, ConnectInfo,
    CsrfConfig, EffectDecision, EffectRequest, ErasedMiddleware, Grant, IntoResponse, IpAddr,
    IpPolicySet, MethodProperties, NonceSource, RateKey, RateLimitPolicy, RateLimiter, Request,
    Response, RouteEntry, RouteError, SecurityValues, Semaphore, SocketAddr, TrustedProxies,
    append_vary, auy_trace_result, client_ip, header, origin_allowed,
};

/// Portas configuradas no boot, imutáveis por requisição.
pub struct RoutePorts {
    pub authorizer: Option<Arc<dyn Authorizer>>,
    pub csrf: Option<CsrfConfig>,
    pub trusted: TrustedProxies,
    pub ip_policy: IpPolicySet,
    pub rate_limit: Option<RateLimitPolicy>,
    pub rate_limiter: Option<Arc<dyn RateLimiter>>,
    pub nonce: Option<Arc<dyn NonceSource>>,
    pub confirmation: Option<Arc<dyn ConfirmationLedger>>,
    pub confirmation_header: &'static str,
    pub canonical_origin: Option<&'static str>,
    pub auth_challenge: Option<&'static str>,
}

/// Estado por rota: um único `Arc` por requisição, em vez de um por porta.
pub struct RouteRuntime<H> {
    pub entry: Arc<RouteEntry>,
    pub ports: RoutePorts,
    pub security: Arc<SecurityValues>,
    pub semaphore: Arc<Semaphore>,
    pub middleware: Arc<[ErasedMiddleware]>,
    pub inner: H,
}
/// Porta de requisição: limites e origem antes do corpo, autoridade depois dele.
pub struct RequestGate<'a> {
    pub entry: &'a RouteEntry,
    pub ports: &'a RoutePorts,
}

impl<'a> RequestGate<'a> {
    pub fn new(ports: &'a RoutePorts, entry: &'a RouteEntry) -> Self {
        Self { entry, ports }
    }
}

impl RequestGate<'_> {
    /// Checagens baratas e independentes do corpo: IP, origem, CSRF e limites.
    ///
    /// Devolve o IP derivado da cadeia confiável para a fase que depende do
    /// método efetivo. Um `_method` nunca produz método seguro, então a
    /// segurança usada por origem/CSRF é a mesma antes e depois do override.
    pub fn check(&self, request: &mut Request) -> Result<Option<IpAddr>, Response> {
        auy_trace_result!(internal, "route", "route.request.check", {
            self.check_inner(request)
        })
    }

    fn check_inner(&self, request: &mut Request) -> Result<Option<IpAddr>, Response> {
        let peer = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0);
        let ip = client_ip(peer, request.headers(), &self.ports.trusted);
        request.extensions_mut().insert(ClientIp(ip));

        let is_safe = MethodProperties::of(request.method()).safe;
        // Nenhum texto do request é evidência de autoridade: só um `Grant`
        // emitido por autorização verificada pode mudar a exigência de CSRF.
        let verified = request.extensions().get::<Grant>().is_some();
        let early = request
            .headers()
            .get("early-data")
            .is_some_and(|value| value.as_bytes() == b"1");
        if early && (!is_safe || !self.ports.ip_policy.is_unrestricted()) {
            return Err(RouteError::TooEarly.into_response());
        }

        if let Some(ip) = ip
            && !self.ports.ip_policy.allows(ip)
        {
            return Err(RouteError::Forbidden.into_response());
        }
        if ip.is_none() && !self.ports.ip_policy.is_unrestricted() {
            return Err(RouteError::Forbidden.into_response());
        }

        self.origin_gate(request, Caller { is_safe, verified })?;

        let csrf_required = !is_safe
            && !verified
            && !self.entry.csrf().skips_csrf()
            && (!self.entry.policy().cookie().is_none()
                || self.entry.auth() == AuthRequirement::Authenticated);
        if csrf_required {
            match self.ports.csrf.as_ref() {
                Some(csrf) => {
                    if let Err(error) = csrf.validate(request.headers()) {
                        return Err(error.into_response());
                    }
                }
                None => {
                    return Err(RouteError::UnsafeManifest {
                        reason: "rota mutante sem CSRF",
                    }
                    .into_response());
                }
            }
        }

        if let (Some(limiter), Some(policy)) =
            (self.ports.rate_limiter.as_ref(), self.ports.rate_limit)
        {
            let key = RateKey {
                operation: self.entry.op(),
                client_ip: ip,
                subject: None,
            };
            if let Err(mut error) = limiter.check(&key, policy) {
                if let RouteError::LimitExceeded { retry_after, .. } = &mut error
                    && retry_after.is_none()
                {
                    *retry_after = policy.retry_after;
                }
                return Err(error.into_response());
            }
        }

        Ok(ip)
    }

    /// Autoridade e confirmação: leem o método efetivo, após o `_method`.
    pub fn authorize(&self, request: &mut Request, ip: Option<IpAddr>) -> Result<(), Response> {
        auy_trace_result!(internal, "route", "route.authority.authorize", {
            if self.entry.auth() == AuthRequirement::Authenticated {
                let Some(authorizer) = self.ports.authorizer.as_ref() else {
                    return Err(RouteError::Unauthenticated.into_response());
                };
                let context = AuthContext {
                    operation: self.entry.op(),
                    method: request.method(),
                    path: request.uri().path(),
                    headers: request.headers(),
                    client_ip: ip,
                };
                if let Err(error) = authorizer.authorize(&context) {
                    return Err(error.into_response());
                }
                request.extensions_mut().insert(Grant::new());
            }
            self.confirm_effect(request, ip)
        })
    }

    /// Pede decisão ao ledger antes de qualquer efeito consequente.
    fn confirm_effect(&self, request: &Request, ip: Option<IpAddr>) -> Result<(), Response> {
        auy_trace_result!(internal, "route", "route.effect.confirm", {
            self.confirm_effect_inner(request, ip)
        })
    }

    fn confirm_effect_inner(&self, request: &Request, ip: Option<IpAddr>) -> Result<(), Response> {
        if !self.entry.effect().requires_confirmation() {
            return Ok(());
        }
        let Some(ledger) = self.ports.confirmation.as_ref() else {
            return Err(RouteError::UnsafeManifest {
                reason: "efeito consequente sem ledger",
            }
            .into_response());
        };
        let effect = EffectRequest {
            operation: self.entry.op(),
            method: request.method(),
            path: request.uri().path(),
            client_ip: ip,
            confirmation: request
                .headers()
                .get(self.ports.confirmation_header)
                .and_then(|value| value.to_str().ok()),
        };
        match ledger.decide(&effect) {
            Ok(EffectDecision::Confirmed) => Ok(()),
            Ok(EffectDecision::Pending { id, diff }) => Err(RouteError::ConfirmationRequired {
                id: id.into(),
                diff: diff.into(),
            }
            .into_response()),
            Ok(EffectDecision::Denied) => Err(RouteError::Forbidden.into_response()),
            Err(error) => Err(error.into_response()),
        }
    }

    /// Origem declarada, `Sec-Fetch-Site` e presença de CSRF antes do efeito.
    fn origin_gate(&self, request: &Request, caller: Caller) -> Result<(), Response> {
        auy_trace_result!(internal, "route", "route.request.origin_gate", {
            self.origin_gate_inner(request, caller)
        })
    }

    fn origin_gate_inner(&self, request: &Request, caller: Caller) -> Result<(), Response> {
        let Caller { is_safe, verified } = caller;
        let deny = || {
            let mut response = RouteError::OriginDenied.into_response();
            append_vary(response.headers_mut(), "Origin");
            response
        };
        if request.headers().contains_key(header::ORIGIN) {
            if !origin_allowed(
                request.headers(),
                self.entry.origins(),
                self.ports.canonical_origin,
            ) {
                return Err(deny());
            }
        } else if !is_safe
            && !verified
            && !self.entry.csrf().is_capability()
            && !request.headers().contains_key(
                self.ports
                    .csrf
                    .as_ref()
                    .map_or("x-csrf-token", CsrfConfig::header_name),
            )
        {
            return Err(deny());
        }

        // `Sec-Fetch-Site: cross-site` só nega quando a política da operação é
        // same-origin; uma origem declarada na allowlist é justamente o caso
        // legítimo de chamada cross-origin.
        if self.entry.origins().allowed().is_empty()
            && request
                .headers()
                .get("sec-fetch-site")
                .is_some_and(|value| value.as_bytes() == b"cross-site")
            && !is_safe
            && !verified
        {
            return Err(deny());
        }
        Ok(())
    }
}

/// Evidência verificada disponível antes das checagens de origem.
#[derive(Clone, Copy, Debug)]
pub struct Caller {
    is_safe: bool,
    verified: bool,
}
