//! Registry fechado: uma operação entra uma vez e o conjunto é imutável depois de `build`.
//!
//! O registry é a única tabela de operações. Projeções (HTTP, MCP, `WebMCP`, AG-UI) derivam dele.

use std::collections::BTreeMap;
use std::sync::Arc;

use http::Method;

use crate::contract::{
    AuthRequirement, Budget, EffectClass, OperationId, OriginPolicy, PathParams, RouteSpec,
    Visibility,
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
}

impl RouteEntry {
    /// Constrói a entrada a partir da especificação.
    pub fn from_spec<R: RouteSpec>() -> Result<Self, RouteError> {
        R::OP.validate()?;
        validate_path(R::OP, R::Params::PATH)?;
        validate_budget(R::OP, R::BUDGET)?;
        let policy = ResponsePolicy::from_spec::<R>()?;
        if matches!(R::CACHE.visibility, Visibility::Public)
            && (R::AUTH == AuthRequirement::Authenticated || !R::COOKIE.is_none())
        {
            return Err(RouteError::PolicyMismatch {
                op: R::OP,
                reason: "resposta pública não pode ser autenticada nem carregar cookie",
            });
        }
        if matches!(R::METHOD, Method::GET | Method::HEAD)
            && !matches!(R::EFFECT, EffectClass::ReadOnly)
        {
            return Err(RouteError::PolicyMismatch {
                op: R::OP,
                reason: "método seguro não pode ter efeito mutante",
            });
        }
        if R::EFFECT.requires_confirmation() {
            return Err(RouteError::UnsafeManifest {
                reason: "efeito consequente exige ledger de confirmação",
            });
        }
        Ok(Self {
            op: R::OP,
            method: R::METHOD,
            path: R::Params::PATH,
            auth: R::AUTH,
            effect: R::EFFECT,
            budget: R::BUDGET,
            origins: R::ORIGINS,
            policy,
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
        let mut by_path: BTreeMap<&'static str, Vec<usize>> = BTreeMap::new();
        let mut seen: Vec<(Method, String, OperationId)> = Vec::new();

        for (index, entry) in entries.iter().enumerate() {
            entry.op.validate()?;
            if by_op.insert(entry.op, index).is_some() {
                return Err(RouteError::DuplicateOperation { op: entry.op });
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
    use crate::contract::{
        AuthRequirement, Budget, CachePlan, CookiePolicy, EffectClass, OperationId, OriginPolicy,
        RouteSpec,
    };
    use crate::policy::ResponsePolicy;

    fn entry(op: &'static str, method: Method, path: &'static str) -> RouteEntry {
        let op = OperationId::try_new(op).expect("op");
        RouteEntry {
            op,
            method,
            path,
            auth: AuthRequirement::Public,
            effect: EffectClass::ReadOnly,
            budget: Budget::DEFAULT,
            origins: OriginPolicy::SAME_ORIGIN,
            policy: ResponsePolicy {
                cache: CachePlan::PRIVATE,
                vary: Box::default(),
                cookie: CookiePolicy::NONE,
                content_type: "application/json",
                content_length: None,
                handler_cache: false,
                etag: crate::contract::ETag::weak("x").expect("etag"),
                origins: OriginPolicy::SAME_ORIGIN,
                headers: Box::default(),
            },
        }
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

    // Ajuda a inferência do trait em teste de compilação.
    fn _assert_spec<R: RouteSpec>() {}
}
