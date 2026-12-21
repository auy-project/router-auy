//! Registry imutável construído no boot.

use std::collections::BTreeMap;
use std::sync::Arc;

use commons_auy::auy_trace_result;
use http::Method;

use crate::contract::OperationId;
use crate::error::RouteError;

use super::RouteEntry;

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
        auy_trace_result!(public, "route", "route.registry.build", {
            Self::build_inner(entries)
        })
    }

    fn build_inner(entries: Vec<RouteEntry>) -> Result<Self, RouteError> {
        let mut by_op: BTreeMap<OperationId, usize> = BTreeMap::new();
        let mut test_names: BTreeMap<String, OperationId> = BTreeMap::new();
        let mut by_path: BTreeMap<&'static str, Vec<usize>> = BTreeMap::new();
        let mut seen: Vec<(Method, String, OperationId)> = Vec::new();

        for (index, entry) in entries.iter().enumerate() {
            entry.op().validate()?;
            if by_op.insert(entry.op(), index).is_some() {
                return Err(RouteError::DuplicateOperation { op: entry.op() });
            }
            if test_names
                .insert(entry.op().test_name(), entry.op())
                .is_some()
            {
                return Err(RouteError::PolicyMismatch {
                    op: entry.op(),
                    reason: "nome de teste de operação colide",
                });
            }
            let normalized = normalize(entry.path());
            if let Some((_, _, with)) = seen
                .iter()
                .find(|(method, path, _)| *method == *entry.method() && *path == normalized)
            {
                return Err(RouteError::RouteConflict {
                    method: entry.method().clone(),
                    path: entry.path().into(),
                    with: *with,
                });
            }
            seen.push((entry.method().clone(), normalized, entry.op()));
            by_path.entry(entry.path()).or_default().push(index);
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
