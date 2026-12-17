//! Registry fechado: uma operação entra uma vez e o conjunto é imutável depois de `build`.
//!
//! O registry é a única tabela de operações. Projeções (HTTP, MCP, `WebMCP`, AG-UI) derivam dele.

use std::collections::BTreeMap;
use std::sync::Arc;

use http::Method;

use crate::contract::{
    AuthRequirement, Budget, CsrfRoute, EffectClass, FormMethod, MethodProperties, OperationId,
    OriginPolicy, PathParams, RouteSpec, Visibility,
};
use crate::error::RouteError;
use crate::policy::ResponsePolicy;

/// Metadados validados de uma operação.
#[derive(Clone, Debug)]
pub struct RouteEntry {
    op: OperationId,
    method: Method,
    path: &'static str,
    auth: AuthRequirement,
    effect: EffectClass,
    budget: Budget,
    origins: OriginPolicy,
    policy: ResponsePolicy,
    csrf: CsrfRoute,
    timeout: Option<std::time::Duration>,
    head_static: bool,
    form_method: FormMethod,
    preload: &'static [&'static str],
    speculation_rules: Option<&'static str>,
    indexable: bool,
}

impl RouteEntry {
    /// Constrói a entrada a partir da especificação.
    pub fn from_spec<R: RouteSpec>() -> Result<Self, RouteError> {
        R::OP.validate()?;
        validate_path(R::OP, R::Params::PATH)?;
        validate_budget(R::OP, R::BUDGET)?;
        let policy = ResponsePolicy::from_spec::<R>()?;
        validate_cross_fields::<R>(&policy)?;
        Ok(Self {
            op: R::OP,
            method: R::METHOD,
            path: R::Params::PATH,
            auth: R::AUTH,
            effect: R::EFFECT,
            budget: R::BUDGET,
            origins: R::ORIGINS,
            csrf: R::CSRF,
            policy,
            timeout: R::TIMEOUT,
            head_static: R::HEAD_STATIC,
            form_method: R::FORM_METHOD,
            preload: R::PRELOAD,
            speculation_rules: R::SPECULATION_RULES,
            indexable: R::INDEXABLE,
        })
    }

    /// Operação.
    #[must_use]
    pub const fn op(&self) -> OperationId {
        self.op
    }

    /// Método.
    #[must_use]
    pub const fn method(&self) -> &Method {
        &self.method
    }

    /// Path com capturas.
    #[must_use]
    pub const fn path(&self) -> &'static str {
        self.path
    }

    /// Requisito de autenticação.
    #[must_use]
    pub const fn auth(&self) -> AuthRequirement {
        self.auth
    }

    /// Classe de efeito.
    #[must_use]
    pub const fn effect(&self) -> EffectClass {
        self.effect
    }

    /// Orçamento.
    #[must_use]
    pub const fn budget(&self) -> Budget {
        self.budget
    }

    /// Política de origem.
    #[must_use]
    pub const fn origins(&self) -> OriginPolicy {
        self.origins
    }

    /// Política de resposta.
    #[must_use]
    pub const fn policy(&self) -> &ResponsePolicy {
        &self.policy
    }

    /// Isenção de CSRF declarada.
    #[must_use]
    pub const fn csrf(&self) -> CsrfRoute {
        self.csrf
    }

    /// Prazo declarado do handler, quando existe.
    #[must_use]
    pub const fn timeout(&self) -> Option<std::time::Duration> {
        self.timeout
    }

    /// Se `HEAD` pode ser respondido sem executar o handler.
    #[must_use]
    pub const fn head_static(&self) -> bool {
        self.head_static
    }

    /// Métodos aceitos via `_method` de formulário.
    #[must_use]
    pub const fn form_method(&self) -> FormMethod {
        self.form_method
    }

    /// Recursos a pré-carregar com `Link: rel=preload`.
    #[must_use]
    pub const fn preload(&self) -> &'static [&'static str] {
        self.preload
    }

    /// Caminho do JSON de Speculation Rules, quando declarado.
    #[must_use]
    pub const fn speculation_rules(&self) -> Option<&'static str> {
        self.speculation_rules
    }

    /// Se a operação pode aparecer no sitemap.
    #[must_use]
    pub const fn indexable(&self) -> bool {
        self.indexable
    }
}

/// Regras cruzadas que só o par (spec, política) revela.
fn validate_cross_fields<R: RouteSpec>(policy: &ResponsePolicy) -> Result<(), RouteError> {
    let op = R::OP;
    let safe = MethodProperties::of(&R::METHOD).safe;
    if safe && !matches!(R::EFFECT, EffectClass::ReadOnly) {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "método seguro não pode ter efeito mutante",
        });
    }
    if matches!(R::CACHE.visibility, Visibility::Public)
        && (R::AUTH == AuthRequirement::Authenticated || !R::COOKIE.is_none())
    {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "resposta pública não pode ser autenticada nem carregar cookie",
        });
    }
    if matches!(R::CACHE.visibility, Visibility::Public)
        && R::CACHE.max_age.is_none()
        && R::CACHE.s_maxage.is_none()
        && R::CACHE.last_modified.is_none()
    {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "resposta pública exige prazo ou Last-Modified",
        });
    }
    if R::CACHE.immutable && R::CACHE.max_age.is_none() {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "cache imutável exige max-age",
        });
    }
    if R::HEAD_STATIC && !policy.handler_cache() && !policy.has_validator() {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "HEAD estático exige ETag ou Last-Modified",
        });
    }
    if R::SPECULATION_RULES.is_some() && R::AUTH == AuthRequirement::Authenticated {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "Speculation Rules não vale em operação autenticada",
        });
    }
    if let Some(path) = R::SPECULATION_RULES
        && (!path.starts_with('/') || path.starts_with("//") || path.contains(['?', '#']))
    {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "Speculation Rules exige caminho interno",
        });
    }
    for path in R::PRELOAD {
        if !path.starts_with('/') || path.starts_with("//") || path.contains(['?', '#']) {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "preload exige caminho interno",
            });
        }
    }
    if R::INDEXABLE && R::METHOD != Method::GET {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "sitemap só projeta operações GET",
        });
    }
    if let Some(reason) = R::CSRF.reason() {
        if reason.trim().is_empty() {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "isenção de CSRF sem motivo",
            });
        }
        if R::ORIGINS.allowed().is_empty() {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "isenção de CSRF exige allowlist de origem",
            });
        }
        if !R::COOKIE.is_none() {
            return Err(RouteError::PolicyMismatch {
                op,
                reason: "isenção de CSRF não vale com cookie de sessão",
            });
        }
    }
    Ok(())
}

fn validate_path(op: OperationId, path: &str) -> Result<(), RouteError> {
    if !path.starts_with('/') {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "path deve começar com /",
        });
    }
    if path.contains("..") || path.contains('\\') || path.contains('\0') {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "path com travessia ou byte proibido",
        });
    }
    Ok(())
}

fn validate_budget(op: OperationId, budget: Budget) -> Result<(), RouteError> {
    if budget.max_concurrent == 0 {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "concorrência deve ser maior que zero",
        });
    }
    if budget.body_bytes == 0 {
        return Err(RouteError::PolicyMismatch {
            op,
            reason: "limite de corpo deve ser maior que zero",
        });
    }
    Ok(())
}

/// Registry imutável.
#[derive(Clone, Debug)]
pub struct RouteRegistry {
    entries: Arc<[RouteEntry]>,
    by_op: BTreeMap<OperationId, usize>,
    by_path: BTreeMap<&'static str, Vec<usize>>,
    operations: Arc<[OperationId]>,
}

impl RouteRegistry {
    /// Valida operações, conflitos e paths.
    pub fn build(entries: Vec<RouteEntry>) -> Result<Self, RouteError> {
        let mut by_op: BTreeMap<OperationId, usize> = BTreeMap::new();
        let mut test_names: BTreeMap<String, OperationId> = BTreeMap::new();
        let mut by_path: BTreeMap<&'static str, Vec<usize>> = BTreeMap::new();
        let mut seen: Vec<(Method, String, OperationId)> = Vec::new();

        for (index, entry) in entries.iter().enumerate() {
            entry.op.validate()?;
            if by_op.insert(entry.op, index).is_some() {
                return Err(RouteError::DuplicateOperation { op: entry.op });
            }
            if test_names.insert(entry.op.test_name(), entry.op).is_some() {
                return Err(RouteError::PolicyMismatch {
                    op: entry.op,
                    reason: "nome de teste de operação colide",
                });
            }
            let normalized = normalize(entry.path);
            if let Some((_, _, with)) = seen
                .iter()
                .find(|(method, path, _)| *method == entry.method && *path == normalized)
            {
                return Err(RouteError::RouteConflict {
                    method: entry.method.clone(),
                    path: entry.path.into(),
                    with: *with,
                });
            }
            seen.push((entry.method.clone(), normalized, entry.op));
            by_path.entry(entry.path).or_default().push(index);
        }

        let mut operations: Vec<OperationId> = by_op.keys().copied().collect();
        operations.sort_unstable();

        Ok(Self {
            entries: Arc::from(entries),
            by_op,
            by_path,
            operations: Arc::from(operations),
        })
    }

    /// Entrada pelo `OperationId`.
    #[must_use]
    pub fn resolve(&self, op: OperationId) -> Option<&RouteEntry> {
        self.by_op
            .get(&op)
            .and_then(|index| self.entries.get(*index))
    }

    /// Entradas registradas no path exato.
    pub fn entries_for_path<'a>(&'a self, path: &str) -> impl Iterator<Item = &'a RouteEntry> + 'a {
        self.by_path
            .get(path)
            .into_iter()
            .flatten()
            .filter_map(|index| self.entries.get(*index))
    }

    /// Todas as entradas.
    #[must_use]
    pub fn entries(&self) -> &[RouteEntry] {
        &self.entries
    }

    /// Operações em ordem canônica.
    #[must_use]
    pub fn valid_operations(&self) -> Arc<[OperationId]> {
        Arc::clone(&self.operations)
    }

    /// Iterador canônico das operações.
    pub fn operations(&self) -> impl Iterator<Item = OperationId> + '_ {
        self.operations.iter().copied()
    }
}

fn normalize(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if segment.starts_with('{') || segment.starts_with('*') {
                "{}"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{AuthRequirement, EffectClass, OperationId, RouteSpec};

    #[derive(serde::Deserialize)]
    struct TestParams;

    impl PathParams for TestParams {
        const PATH: &'static str = "/a";

        fn to_uri(&self) -> http::Uri {
            http::Uri::from_static("/a")
        }
    }

    impl crate::contract::sealed::Sealed for TestParams {}

    struct TestSpec;

    impl crate::contract::sealed::Sealed for TestSpec {}

    impl RouteSpec for TestSpec {
        const OP: OperationId = OperationId::from_static("show");
        const METHOD: Method = Method::GET;
        const AUTH: AuthRequirement = AuthRequirement::Public;
        const EFFECT: EffectClass = EffectClass::ReadOnly;
        type Params = TestParams;
        type Body = ();
        type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
    }

    fn entry(op: &'static str, method: Method, path: &'static str) -> RouteEntry {
        let mut entry = RouteEntry::from_spec::<TestSpec>().expect("entry");
        entry.op = OperationId::try_new(op).expect("op");
        entry.method = method;
        entry.path = path;
        entry
    }

    #[test]
    fn duplicate_operation_is_rejected() {
        let error = RouteRegistry::build(vec![
            entry("show", Method::GET, "/a"),
            entry("show", Method::POST, "/b"),
        ])
        .expect_err("duplicate");
        assert!(matches!(error, RouteError::DuplicateOperation { .. }));
    }

    #[test]
    fn normalized_conflict_is_rejected() {
        let error = RouteRegistry::build(vec![
            entry("first", Method::GET, "/users/{id}"),
            entry("second", Method::GET, "/users/{name}"),
        ])
        .expect_err("conflict");
        assert!(matches!(error, RouteError::RouteConflict { .. }));
    }

    #[test]
    fn static_and_param_coexist() {
        let registry = RouteRegistry::build(vec![
            entry("static", Method::GET, "/users/me"),
            entry("dynamic", Method::GET, "/users/{id}"),
        ])
        .expect("registry");
        assert_eq!(registry.entries().len(), 2);
    }

    #[test]
    fn unknown_operation_resolves_none() {
        let registry =
            RouteRegistry::build(vec![entry("show", Method::GET, "/a")]).expect("registry");
        assert!(
            registry
                .resolve(OperationId::from_static("missing"))
                .is_none()
        );
    }

    #[test]
    fn operations_are_canonical() {
        let registry = RouteRegistry::build(vec![
            entry("zeta", Method::GET, "/z"),
            entry("alpha", Method::GET, "/a"),
        ])
        .expect("registry");
        assert_eq!(
            registry.operations().collect::<Vec<_>>(),
            vec![
                OperationId::from_static("alpha"),
                OperationId::from_static("zeta")
            ]
        );
    }

    use crate::contract::{CachePlan, CookiePolicy};

    macro_rules! spec_variant {
        ($name:ident, method: $method:expr, effect: $effect:expr $(, $key:ident : $ty:ty = $value:expr)*) => {
            struct $name;
            impl crate::contract::sealed::Sealed for $name {}
            impl RouteSpec for $name {
                const OP: OperationId = OperationId::from_static(stringify!($name));
                const METHOD: Method = $method;
                const AUTH: AuthRequirement = AuthRequirement::Public;
                const EFFECT: EffectClass = $effect;
                type Params = TestParams;
                type Body = ();
                type Output = http::Response<http_body_util::Empty<bytes::Bytes>>;
                $( const $key: $ty = $value; )*
            }
        };
    }

    spec_variant!(MutatingGet, method: Method::GET, effect: EffectClass::Mutating);
    spec_variant!(
        PublicNoMaxAge,
        method: Method::GET,
        effect: EffectClass::ReadOnly,
        CACHE: CachePlan = CachePlan {
            visibility: Visibility::Public,
            max_age: None,
            s_maxage: None,
            immutable: false,
            version: "v",
            last_modified: None,
        }
    );
    spec_variant!(
        ImmutableNoMaxAge,
        method: Method::GET,
        effect: EffectClass::ReadOnly,
        CACHE: CachePlan = CachePlan {
            visibility: Visibility::Private,
            max_age: None,
            s_maxage: None,
            immutable: true,
            version: "v",
            last_modified: None,
        }
    );
    spec_variant!(
        StaticHeadNoValidator,
        method: Method::HEAD,
        effect: EffectClass::ReadOnly,
        HEAD_STATIC: bool = true
    );
    spec_variant!(
        ExemptBlankReason,
        method: Method::GET,
        effect: EffectClass::ReadOnly,
        CSRF: CsrfRoute = CsrfRoute::Exempt(" "),
        ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"])
    );
    spec_variant!(
        ExemptNoOrigins,
        method: Method::GET,
        effect: EffectClass::ReadOnly,
        CSRF: CsrfRoute = CsrfRoute::Exempt("webhook assinado")
    );
    spec_variant!(
        ExemptWithCookie,
        method: Method::GET,
        effect: EffectClass::ReadOnly,
        CSRF: CsrfRoute = CsrfRoute::Exempt("webhook assinado"),
        ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"]),
        COOKIE: CookiePolicy = CookiePolicy::session("__Host-session")
    );
    spec_variant!(
        ExemptWithOrigin,
        method: Method::GET,
        effect: EffectClass::ReadOnly,
        CSRF: CsrfRoute = CsrfRoute::Exempt("webhook assinado"),
        ORIGINS: OriginPolicy = OriginPolicy::new(&["https://api.example"])
    );

    fn spec_error<R: RouteSpec>() -> RouteError {
        RouteEntry::from_spec::<R>().expect_err("spec deveria ser recusada")
    }

    #[test]
    fn safe_method_cannot_mutate() {
        assert!(matches!(
            spec_error::<MutatingGet>(),
            RouteError::PolicyMismatch { .. }
        ));
    }

    #[test]
    fn public_cache_requires_freshness() {
        assert!(matches!(
            spec_error::<PublicNoMaxAge>(),
            RouteError::PolicyMismatch { .. }
        ));
    }

    #[test]
    fn immutable_cache_requires_max_age() {
        assert!(matches!(
            spec_error::<ImmutableNoMaxAge>(),
            RouteError::PolicyMismatch { .. }
        ));
    }

    #[test]
    fn static_head_requires_validator() {
        assert!(matches!(
            spec_error::<StaticHeadNoValidator>(),
            RouteError::PolicyMismatch { .. }
        ));
    }

    #[test]
    fn csrf_exemption_requires_reason() {
        assert!(matches!(
            spec_error::<ExemptBlankReason>(),
            RouteError::PolicyMismatch { .. }
        ));
    }

    #[test]
    fn csrf_exemption_requires_origin_allowlist() {
        assert!(matches!(
            spec_error::<ExemptNoOrigins>(),
            RouteError::PolicyMismatch { .. }
        ));
    }

    #[test]
    fn csrf_exemption_refuses_session_cookie() {
        assert!(matches!(
            spec_error::<ExemptWithCookie>(),
            RouteError::PolicyMismatch { .. }
        ));
    }

    #[test]
    fn csrf_exemption_with_origin_is_accepted() {
        let entry = RouteEntry::from_spec::<ExemptWithOrigin>().expect("entry");
        assert!(entry.csrf().is_exempt());
    }

    // Ajuda a inferência do trait em teste de compilação.
    fn _assert_spec<R: RouteSpec>() {}
}
