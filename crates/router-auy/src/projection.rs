//! Projeção da superfície de IA: tools, formulários `WebMCP` e eventos AG-UI.
//!
//! Tudo deriva do [`RouteRegistry`]; nenhuma operação nasce fora dele. A ordem é a
//! canônica das operações, para que tools, formulários e eventos sejam determinísticos.

use commons_auy::auy_trace;
use http::Method;

use crate::contract::{AuthRequirement, EffectClass, OperationId};
use crate::registry::RouteRegistry;

/// Descrição de uma operação exposta como tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolDescriptor {
    /// Operação de origem.
    pub operation: OperationId,
    /// Método HTTP.
    pub method: Method,
    /// Path com capturas.
    pub path: &'static str,
    /// Requisito de autenticação.
    pub auth: AuthRequirement,
    /// Classe de efeito.
    pub effect: EffectClass,
    /// Se a operação exige confirmação humana.
    pub requires_confirmation: bool,
    /// Texto para o modelo. Caminho frio: só é montado ao projetar a superfície.
    pub description: String,
}

/// Formulário `WebMCP` de uma tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WebMcpForm<'a> {
    /// Path que recebe a chamada.
    pub action: &'a str,
    /// Método HTTP.
    pub method: &'a Method,
    /// Operação nomeada.
    pub name: OperationId,
    /// Descrição emprestada da tool.
    pub description: &'a str,
    /// Se a tool exige confirmação humana.
    pub requires_confirmation: bool,
}

/// Evento AG-UI emitido durante a execução de uma tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentEvent {
    /// A tool foi proposta ao modelo.
    ToolProposed {
        /// Operação proposta.
        operation: OperationId,
    },
    /// A tool terminou.
    ToolCompleted {
        /// Operação concluída.
        operation: OperationId,
        /// Se terminou com sucesso.
        ok: bool,
    },
    /// O usuário pediu interrupção.
    InterruptRequested {
        /// Operação interrompida.
        operation: OperationId,
    },
}

impl AgentEvent {
    /// Operação referida pelo evento.
    #[must_use]
    pub const fn operation(&self) -> OperationId {
        match self {
            Self::ToolProposed { operation }
            | Self::ToolCompleted { operation, .. }
            | Self::InterruptRequested { operation } => *operation,
        }
    }
}

/// Se o path tem captura (`{nome}` ou `*resto`).
fn is_parameterized(path: &str) -> bool {
    path.contains('{') || path.contains('*')
}

/// Rótulo do efeito na descrição enviada ao modelo.
fn effect_hint(effect: EffectClass) -> &'static str {
    match effect {
        EffectClass::ReadOnly => "somente leitura",
        EffectClass::Mutating => "mutação reversível",
        EffectClass::Consequential => "efeito consequente, exige confirmação",
    }
}

/// Rótulo da autenticação na descrição enviada ao modelo.
fn auth_hint(auth: AuthRequirement) -> &'static str {
    match auth {
        AuthRequirement::Public => "sem autenticação",
        AuthRequirement::Authenticated => "exige autenticação",
    }
}

/// Superfície de IA derivada de um registry.
#[derive(Clone, Debug, Default)]
pub struct Surface {
    tools: Vec<ToolDescriptor>,
}

impl Surface {
    /// Projeta as operações visíveis para `origin`.
    ///
    /// Uma entrada entra quando a política é same-origin (lista vazia) ou quando
    /// `origin` está na allowlist. A ordem segue [`RouteRegistry::operations`].
    #[must_use]
    pub fn from_registry(registry: &RouteRegistry, origin: &str, canonical_origin: &str) -> Self {
        auy_trace!(public, "route", "route.projection.from_registry", {
            from_registry_inner(registry, origin, canonical_origin)
        })
    }
}

fn from_registry_inner(registry: &RouteRegistry, origin: &str, canonical_origin: &str) -> Surface {
    let tools = registry
        .operations()
        .filter_map(|operation| registry.resolve(operation))
        .filter(|entry| {
            let origins = entry.origins();
            if origins.allowed().is_empty() {
                origin == canonical_origin
            } else {
                origins.allows(origin)
            }
        })
        .map(|entry| ToolDescriptor {
            operation: entry.op(),
            method: entry.method().clone(),
            path: entry.path(),
            auth: entry.auth(),
            effect: entry.effect(),
            requires_confirmation: entry.effect().requires_confirmation(),
            description: format!(
                "Operação {}: {}; {}",
                entry.op(),
                effect_hint(entry.effect()),
                auth_hint(entry.auth())
            ),
        })
        .collect();
    Surface { tools }
}

impl Surface {
    /// Tools na ordem canônica.
    #[must_use]
    pub fn tools(&self) -> &[ToolDescriptor] {
        auy_trace!(public, "route", "route.projection.tools", { &self.tools })
    }

    /// Um formulário `WebMCP` por tool, na mesma ordem.
    ///
    /// Operação com captura no path não vira formulário: `action="{id}"` não é
    /// URL, e emitir um formulário que não navega seria esconder o endpoint. Ela
    /// continua na lista de tools, que é a projeção que aceita parâmetro.
    pub fn webmcp_forms(&self) -> impl Iterator<Item = WebMcpForm<'_>> {
        self.tools
            .iter()
            .filter(|tool| !is_parameterized(tool.path))
            .map(|tool| WebMcpForm {
                action: tool.path,
                method: &tool.method,
                name: tool.operation,
                description: &tool.description,
                requires_confirmation: tool.requires_confirmation,
            })
    }

    /// Eventos de proposta para cada tool, na ordem canônica.
    ///
    /// Conclusão e interrupção só nascem de execução real, não desta projeção.
    #[must_use]
    pub fn agent_events(&self) -> Vec<AgentEvent> {
        self.tools
            .iter()
            .map(|tool| AgentEvent::ToolProposed {
                operation: tool.operation,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;
    use http::{Method, Uri};
    use http_body_util::Empty;
    use serde::Deserialize;

    use super::{AgentEvent, Surface};
    use crate::contract::{
        AuthRequirement, EffectClass, OperationId, OriginPolicy, PathParams, RouteSpec,
        sealed::Sealed,
    };
    use crate::registry::{RouteEntry, RouteRegistry};

    type Output = http::Response<Empty<Bytes>>;

    macro_rules! spec {
        ($spec:ident, $params:ident, $op:literal, $path:literal, $origins:expr) => {
            #[derive(Deserialize)]
            struct $params;

            impl PathParams for $params {
                const PATH: &'static str = $path;

                fn to_uri(&self) -> Uri {
                    Uri::from_static($path)
                }
            }

            impl Sealed for $params {}

            struct $spec;

            impl Sealed for $spec {}

            impl RouteSpec for $spec {
                const OP: OperationId = OperationId::from_static($op);
                const METHOD: Method = Method::GET;
                const AUTH: AuthRequirement = AuthRequirement::Public;
                const EFFECT: EffectClass = EffectClass::ReadOnly;
                const ORIGINS: OriginPolicy = $origins;
                type Params = $params;
                type Body = ();
                type Query = ();
                type Output = Output;
            }
        };
    }

    spec!(
        AlphaSpec,
        AlphaParams,
        "alpha",
        "/alpha",
        OriginPolicy::SAME_ORIGIN
    );
    spec!(
        BetaSpec,
        BetaParams,
        "beta",
        "/beta",
        OriginPolicy::new(&["https://app.example"])
    );
    spec!(
        GammaSpec,
        GammaParams,
        "gamma",
        "/gamma",
        OriginPolicy::new(&["https://app.example"])
    );

    fn registry() -> RouteRegistry {
        RouteRegistry::build(vec![
            RouteEntry::from_spec::<AlphaSpec>().expect("alpha"),
            RouteEntry::from_spec::<BetaSpec>().expect("beta"),
            RouteEntry::from_spec::<GammaSpec>().expect("gamma"),
        ])
        .expect("registry")
    }

    fn operations(surface: &Surface) -> Vec<OperationId> {
        surface.tools().iter().map(|tool| tool.operation).collect()
    }

    #[test]
    fn same_origin_requires_canonical_origin() {
        let registry = registry();
        let excluded =
            Surface::from_registry(&registry, "https://evil.example", "https://app.example");
        assert!(
            excluded
                .tools()
                .iter()
                .all(|tool| tool.operation != OperationId::from_static("alpha"))
        );
        let included =
            Surface::from_registry(&registry, "https://app.example", "https://app.example");
        assert!(
            included
                .tools()
                .iter()
                .any(|tool| tool.operation == OperationId::from_static("alpha"))
        );
    }

    #[test]
    fn disallowed_origin_excludes_policy_entries() {
        let surface =
            Surface::from_registry(&registry(), "https://evil.example", "https://app.example");
        assert!(
            surface
                .tools()
                .iter()
                .all(|tool| tool.operation != OperationId::from_static("beta"))
        );
    }

    #[test]
    fn allowed_origin_includes_policy_entries() {
        let surface =
            Surface::from_registry(&registry(), "https://app.example", "https://app.example");
        assert_eq!(
            operations(&surface),
            vec![
                OperationId::from_static("alpha"),
                OperationId::from_static("beta"),
                OperationId::from_static("gamma"),
            ]
        );
    }

    #[test]
    fn tool_names_match_registry_operations() {
        let registry = registry();
        let surface =
            Surface::from_registry(&registry, "https://app.example", "https://app.example");
        assert_eq!(
            operations(&surface),
            registry.operations().collect::<Vec<_>>()
        );
    }

    #[test]
    fn descriptions_name_operation_effect_and_auth() {
        let surface =
            Surface::from_registry(&registry(), "https://app.example", "https://app.example");
        for tool in surface.tools() {
            assert!(tool.description.contains(&tool.operation.to_string()));
            assert!(tool.description.contains("somente leitura"));
            assert!(tool.description.contains("sem autenticação"));
        }
    }

    #[test]
    fn parameterized_path_has_no_form() {
        #[derive(Deserialize)]
        struct ItemParams;

        impl PathParams for ItemParams {
            const PATH: &'static str = "/items/{id}";

            fn to_uri(&self) -> Uri {
                Uri::from_static("/items/1")
            }
        }

        impl Sealed for ItemParams {}

        struct ItemSpec;

        impl Sealed for ItemSpec {}

        impl RouteSpec for ItemSpec {
            const OP: OperationId = OperationId::from_static("show_item");
            const METHOD: Method = Method::GET;
            const AUTH: AuthRequirement = AuthRequirement::Public;
            const EFFECT: EffectClass = EffectClass::ReadOnly;
            type Params = ItemParams;
            type Body = ();
            type Query = ();
            type Output = Output;
        }

        let registry =
            RouteRegistry::build(vec![RouteEntry::from_spec::<ItemSpec>().expect("item")])
                .expect("registry");
        let surface =
            Surface::from_registry(&registry, "https://app.example", "https://app.example");
        assert_eq!(surface.tools().len(), 1);
        assert_eq!(surface.webmcp_forms().count(), 0);
    }

    #[test]
    fn forms_have_same_size_and_order_as_tools() {
        let surface =
            Surface::from_registry(&registry(), "https://app.example", "https://app.example");
        let tools = surface.tools();
        let forms = surface.webmcp_forms().collect::<Vec<_>>();
        assert_eq!(tools.len(), forms.len());
        for (tool, form) in tools.iter().zip(forms) {
            assert_eq!(form.action, tool.path);
            assert_eq!(form.method, &tool.method);
            assert_eq!(form.name, tool.operation);
            assert_eq!(form.description, tool.description.as_str());
            assert_eq!(form.requires_confirmation, tool.requires_confirmation);
        }
    }

    #[test]
    fn events_reference_registered_operations_in_order() {
        let registry = registry();
        let surface =
            Surface::from_registry(&registry, "https://app.example", "https://app.example");
        let expected = surface
            .tools()
            .iter()
            .map(|tool| AgentEvent::ToolProposed {
                operation: tool.operation,
            })
            .collect::<Vec<_>>();
        let events = surface.agent_events();
        assert_eq!(events.len(), surface.tools().len());
        assert_eq!(events, expected);
        for event in &events {
            assert!(registry.resolve(event.operation()).is_some());
        }
    }
}
