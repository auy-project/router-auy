#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::{
    Arc, AuthContext, AuthMechanism, AuthRequirement, Authorizer, ClientIp, ConfirmationLedger,
    ConnectInfo, CsrfConfig, EffectDecision, EffectRequest, ErasedMiddleware, Grant, IntoResponse,
    IpAddr, IpPolicySet, MethodProperties, NonceSource, RateKey, RateLimitPolicy, RateLimiter,
    Request, Response, RouteEntry, RouteError, SecurityValues, Semaphore, SocketAddr,
    TrustedProxies, append_vary, auy_trace_result, client_ip, header, origin_allowed,
};

/// Slot preenchido uma vez no `finish()` com a origem canônica normalizada.
pub type CanonicalOriginSlot = Arc<std::sync::OnceLock<Option<Arc<str>>>>;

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
    pub canonical_origin: CanonicalOriginSlot,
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

/// Porta de requisição: borda antes da autoridade, autoridade antes do efeito.
pub struct RequestGate<'a> {
    pub entry: &'a RouteEntry,
    pub ports: &'a RoutePorts,
}

impl<'a> RequestGate<'a> {
    /// Constrói a porta para a rota.
    pub fn new(ports: &'a RoutePorts, entry: &'a RouteEntry) -> Self {
        Self { entry, ports }
    }
}

impl RequestGate<'_> {
    /// Checagens baratas de borda: IP, `early-data`, allowlist de `Origin` e
    /// rate limit. Não lê o corpo nem decide autenticação.
    ///
    /// `Sec-Fetch-*` e CSRF dependem do mecanismo devolvido pelo `Authorizer` e
    /// ficam em [`Self::authorize`], depois da decisão e antes do efeito.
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

        self.origin_gate(request)?;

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

    /// Allowlist de `Origin` presente, antes da autenticação.
    fn origin_gate(&self, request: &Request) -> Result<(), Response> {
        auy_trace_result!(internal, "route", "route.request.origin_gate", {
            let canonical = self
                .ports
                .canonical_origin
                .get()
                .and_then(|value| value.as_deref());
            if request.headers().contains_key(header::ORIGIN)
                && !origin_allowed(request.headers(), self.entry.origins(), canonical)
            {
                return Err(origin_denied());
            }
            Ok(())
        })
    }

    /// Autoriza, aplica CSRF/origem dependentes do mecanismo e pede confirmação
    /// ao ledger antes de qualquer efeito.
    pub async fn authorize(
        &self,
        request: &mut Request,
        ip: Option<IpAddr>,
    ) -> Result<(), Response> {
        auy_trace_result!(internal, "route", "route.authority.authorize", {
            self.authorize_inner(request, ip).await
        })
    }

    async fn authorize_inner(
        &self,
        request: &mut Request,
        ip: Option<IpAddr>,
    ) -> Result<(), Response> {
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
                effect: self.entry.effect(),
            };
            let authorization = match authorizer.decide(&context).await {
                Ok(authorization) => authorization,
                Err(error) => return Err(error.into_response()),
            };
            request.extensions_mut().insert(Grant::new(authorization));
        }
        self.post_auth_gate(request).await?;
        self.confirm_effect(request, ip).await
    }

    /// Checagens pós-autenticação que dependem do mecanismo verificado.
    async fn post_auth_gate(&self, request: &mut Request) -> Result<(), Response> {
        let is_safe = MethodProperties::of(request.method()).safe;
        let mechanism = request.extensions().get::<Grant>().map(Grant::mechanism);
        let verified_exempt = matches!(
            mechanism,
            Some(AuthMechanism::Bearer | AuthMechanism::Capability)
        );
        let capability = self.entry.csrf().is_capability();
        let csrf_free = capability || self.entry.csrf().is_stateless();

        if self.entry.origins().allowed().is_empty()
            && request
                .headers()
                .get("sec-fetch-site")
                .is_some_and(|value| value.as_bytes() == b"cross-site")
            && !is_safe
            && !verified_exempt
            && !capability
        {
            return Err(origin_denied());
        }

        let csrf_required = !is_safe
            && !self.entry.csrf().skips_csrf()
            && !verified_exempt
            && (self.entry.policy().has_cookies()
                || self.entry.auth() == AuthRequirement::Authenticated);

        // Rota sem CSRF obrigatório (pública, sem cookie): o header explícito
        // ou `Origin` continua sendo a única forma de distinguir navegação
        // legítima de POST opaco, como antes do grant existir.
        if !is_safe
            && !csrf_required
            && !verified_exempt
            && !csrf_free
            && !request.headers().contains_key(header::ORIGIN)
        {
            let header = self
                .ports
                .csrf
                .as_ref()
                .map_or("x-csrf-token", CsrfConfig::header_name);
            if !request.headers().contains_key(header) {
                return Err(origin_denied());
            }
        }

        if csrf_required {
            let Some(csrf) = self.ports.csrf.as_ref() else {
                return Err(RouteError::UnsafeManifest {
                    reason: "rota mutante sem CSRF",
                }
                .into_response());
            };
            let form_token = if request.headers().contains_key(csrf.header_name()) {
                None
            } else {
                match crate::form_method::field_value(
                    request,
                    csrf.field_name(),
                    self.entry.budget().body_bytes,
                )
                .await
                {
                    Ok(token) => token,
                    Err(error) => return Err(error.into_response()),
                }
            };
            if let Err(error) = csrf.validate_with_token(request.headers(), form_token.as_deref()) {
                return Err(error.into_response());
            }
        }
        Ok(())
    }

    /// Pede decisão assíncrona ao ledger antes de qualquer efeito consequente.
    async fn confirm_effect(
        &self,
        request: &mut Request,
        ip: Option<IpAddr>,
    ) -> Result<(), Response> {
        auy_trace_result!(internal, "route", "route.effect.confirm", {
            self.confirm_effect_inner(request, ip).await
        })
    }

    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "o future Send não pode segurar &Request, pois Request não é Sync"
    )]
    async fn confirm_effect_inner(
        &self,
        request: &mut Request,
        ip: Option<IpAddr>,
    ) -> Result<(), Response> {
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
            effect: self.entry.effect(),
            grant: request.extensions().get::<Grant>(),
            headers: request.headers(),
            confirmation: request
                .headers()
                .get(self.ports.confirmation_header)
                .and_then(|value| value.to_str().ok()),
        };
        match ledger.decide_async(&effect).await {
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
}

fn origin_denied() -> Response {
    let mut response = RouteError::OriginDenied.into_response();
    append_vary(response.headers_mut(), "Origin");
    response
}
