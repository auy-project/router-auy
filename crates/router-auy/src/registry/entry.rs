//! Metadados validados de uma operação e validação local da especificação.

use http::Method;

use commons_auy::auy_trace_result;

use crate::contract::{
    AuthRequirement, Budget, CsrfRoute, EffectClass, FormMethod, OperationId, OriginPolicy,
    PathParams, RouteSpec,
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
        auy_trace_result!(public, "route", "route.entry.from_spec", {
            Self::from_spec_inner::<R>()
        })
    }

    fn from_spec_inner<R: RouteSpec>() -> Result<Self, RouteError> {
        R::OP.validate()?;
        validate_path(R::OP, R::Params::PATH)?;
        validate_budget(R::OP, R::BUDGET)?;
        let policy = ResponsePolicy::from_spec::<R>()?;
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

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
