use super::*;

/// Builder de rotas.
pub struct Routes<S = ()> {
    pub(crate) router: Router<S>,
    pub(crate) state: S,
    pub(crate) entries: Vec<RouteEntry>,
    pub(crate) matcher: matchit::Router<()>,
    pub(crate) paths: BTreeSet<&'static str>,
    pub(crate) path_owners: BTreeMap<&'static str, OperationId>,
    pub(crate) security: crate::policy::SecurityHeaders,
    pub(crate) methods: Vec<(Method, String, OperationId)>,
    pub(crate) errors: Vec<RouteError>,
    pub(crate) route_middleware: Vec<ErasedMiddleware>,
    pub(crate) middleware: Vec<ErasedMiddleware>,
    pub(crate) authorizer: Option<Arc<dyn Authorizer>>,
    pub(crate) csrf: Option<CsrfConfig>,
    pub(crate) trusted: TrustedProxies,
    pub(crate) ip_policy: IpPolicySet,
    pub(crate) rate_limit: Option<RateLimitPolicy>,
    pub(crate) rate_limiter: Option<Arc<dyn RateLimiter>>,
    pub(crate) nonce: Option<Arc<dyn NonceSource>>,
    pub(crate) confirmation: Option<Arc<dyn ConfirmationLedger>>,
    pub(crate) confirmation_header: &'static str,
    pub(crate) canonical_origin: Option<Arc<str>>,
    pub(crate) canonical_slot: CanonicalOriginSlot,
    pub(crate) asset_prefixes: Vec<&'static str>,
    pub(crate) specials: Vec<crate::special::SpecialFile>,
    pub(crate) auth_challenge: Option<&'static str>,
    pub(crate) canonical_redirects: bool,
    pub(crate) response_headers: Vec<(&'static str, &'static str)>,
    pub(crate) mounted: bool,
}

impl<S> Routes<S>
where
    S: Clone + Send + Sync + 'static,
{
    fn base(state: S) -> Self {
        Self {
            state,
            router: Router::new(),
            entries: Vec::new(),
            matcher: matchit::Router::new(),
            paths: BTreeSet::new(),
            path_owners: BTreeMap::new(),
            methods: Vec::new(),
            errors: Vec::new(),
            route_middleware: Vec::new(),
            middleware: Vec::new(),
            authorizer: None,
            csrf: None,
            trusted: TrustedProxies::default(),
            ip_policy: IpPolicySet::default(),
            rate_limit: None,
            rate_limiter: None,
            nonce: None,
            confirmation: None,
            confirmation_header: "x-confirmation-id",
            canonical_origin: None,
            canonical_slot: Arc::new(std::sync::OnceLock::new()),
            asset_prefixes: Vec::new(),
            specials: Vec::new(),
            auth_challenge: None,
            canonical_redirects: false,
            response_headers: Vec::new(),
            security: crate::policy::SecurityHeaders::MODERN,
            mounted: false,
        }
    }

    /// Começa vazio com o estado que os handlers recebem.
    #[must_use]
    pub fn new(state: S) -> Self {
        Self::base(state)
    }
}

impl<S> Routes<S> {
    pub(crate) fn reject_late_config(&mut self) {
        if self.mounted {
            self.errors.push(RouteError::UnsafeManifest {
                reason: "configuração declarada depois do mount",
            });
        }
    }

    /// Declara a porta de autorização.
    #[must_use]
    pub fn with_authorizer(mut self, authorizer: Arc<dyn Authorizer>) -> Self {
        self.reject_late_config();
        self.authorizer = Some(authorizer);
        self
    }

    /// Declara a política de CSRF.
    #[must_use]
    pub fn with_csrf(mut self, csrf: CsrfConfig) -> Self {
        self.reject_late_config();
        self.csrf = Some(csrf);
        self
    }

    /// Declara proxies confiáveis.
    #[must_use]
    pub fn with_trusted_proxies(mut self, trusted: TrustedProxies) -> Self {
        self.reject_late_config();
        self.trusted = trusted;
        self
    }

    /// Declara política de IP.
    #[must_use]
    pub fn with_ip_policy(mut self, policy: IpPolicySet) -> Self {
        self.reject_late_config();
        self.ip_policy = policy;
        self
    }

    /// Declara rate limit e sua porta.
    #[must_use]
    pub fn with_rate_limit(
        mut self,
        policy: RateLimitPolicy,
        limiter: Arc<dyn RateLimiter>,
    ) -> Self {
        self.reject_late_config();
        self.rate_limit = Some(policy);
        self.rate_limiter = Some(limiter);
        self
    }

    /// Declara o ledger de confirmação de efeitos consequentes.
    #[must_use]
    pub fn with_confirmation(mut self, ledger: Arc<dyn ConfirmationLedger>) -> Self {
        self.reject_late_config();
        self.confirmation = Some(ledger);
        self
    }

    /// Nome do header que carrega o id de confirmação.
    #[must_use]
    pub fn with_confirmation_header(mut self, header: &'static str) -> Self {
        self.reject_late_config();
        self.confirmation_header = header;
        self
    }

    /// Declara a fonte de nonce de CSP.
    #[must_use]
    pub fn with_nonce_source(mut self, nonce: Arc<dyn NonceSource>) -> Self {
        self.reject_late_config();
        self.nonce = Some(nonce);
        self
    }

    /// Declara a origem canônica do app. Obrigatória para rotas same-origin não seguras.
    ///
    /// Aceita `&'static str`, `String` ou `Arc<str>`; a normalização (esquema/host
    /// minúsculos, porta default removida) e a validação acontecem uma vez no `finish()`.
    #[must_use]
    pub fn with_canonical_origin(mut self, origin: impl Into<Arc<str>>) -> Self {
        self.reject_late_config();
        self.canonical_origin = Some(origin.into());
        self
    }

    /// Declara o desafio `WWW-Authenticate` das respostas `401`.
    ///
    /// Obrigatório quando existe operação autenticada: a RFC 9110 exige o
    /// challenge, e o valor é do esquema de autenticação do app (`Bearer
    /// realm="api"`), nunca inventado aqui.
    #[must_use]
    pub fn with_auth_challenge(mut self, challenge: &'static str) -> Self {
        self.reject_late_config();
        self.auth_challenge = Some(challenge);
        self
    }

    /// Redireciona requisições cujo `Host` difere da origem canônica (`308`, mesmo path).
    ///
    /// Desligado por default: em desenvolvimento e atrás de proxy o `Host`
    /// legítimo pode diferir da origem pública.
    #[must_use]
    pub fn with_canonical_redirects(mut self) -> Self {
        self.reject_late_config();
        self.canonical_redirects = true;
        self
    }

    /// Declara os headers de segurança aplicados a toda resposta.
    ///
    /// O default é [`crate::policy::SecurityHeaders::MODERN`]; `NONE` desliga os extras.
    #[must_use]
    pub fn with_security_headers(mut self, security: crate::policy::SecurityHeaders) -> Self {
        self.reject_late_config();
        self.security = security;
        self
    }

    /// Defaults de header para todas as respostas, inclusive erros e assets.
    ///
    /// Pares inválidos ou que tentem alterar o baseline de segurança falham no
    /// `finish()`. Um header já presente na resposta vence o default global.
    #[must_use]
    pub fn with_response_headers<I>(mut self, headers: I) -> Self
    where
        I: IntoIterator<Item = (&'static str, &'static str)>,
    {
        self.reject_late_config();
        self.response_headers.extend(headers);
        self
    }

    /// Middleware aplicado a todas as rotas montadas, na ordem declarada.
    #[must_use]
    #[doc(hidden)]
    pub fn with_middleware<I>(mut self, middleware: I) -> Self
    where
        I: IntoIterator<Item = ErasedMiddleware>,
    {
        self.reject_late_config();
        self.middleware.extend(middleware);
        self
    }

    /// Costura interna: middleware aplicado somente ao próximo `mount`.
    ///
    /// A fila é consumida no início da montagem, mesmo que a rota seja recusada.
    #[doc(hidden)]
    #[must_use]
    pub fn with_route_middleware<I>(mut self, middleware: I) -> Self
    where
        I: IntoIterator<Item = ErasedMiddleware>,
    {
        self.reject_late_config();
        self.route_middleware.extend(middleware);
        self
    }

    /// Costura interna usada por `#[route]`; não é superfície de uso.
    #[doc(hidden)]
    pub fn mount<R, H, Fut>(self, handler: H) -> Self
    where
        R: RouteSpec + 'static,
        R::Params: FromRequestParts<S> + Send,
        <R::Params as FromRequestParts<S>>::Rejection: Into<RouteError>,
        H: FnOnce(Ctx<R>) -> Fut + Clone + Send + Sync + 'static,
        Fut: Future<Output = RouteResult> + Send + 'static,
        S: Clone + Send + Sync + 'static,
    {
        auy_trace!(public, "route", "route.mount", {
            let wrapped = move |ctx: Ctx<R>| {
                let handler = handler.clone();
                async move { handler(ctx).await }
            };
            self.mount_operation::<R, _, _>(wrapped)
        })
    }

    /// Costura interna para testes com extractors adicionais; não é superfície de uso.
    #[doc(hidden)]
    pub fn mount_raw<R, H, T>(self, handler: H) -> Self
    where
        R: RouteSpec,
        H: Handler<T, S>,
        T: 'static,
        S: Clone + Send + Sync + 'static,
    {
        auy_trace!(public, "route", "route.mount", {
            self.mount_operation::<R, H, T>(handler)
        })
    }
}
