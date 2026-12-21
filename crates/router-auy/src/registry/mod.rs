//! Registry fechado: uma operação entra uma vez e o conjunto é imutável depois de `build`.
//!
//! O registry é a única tabela de operações. Projeções (HTTP, MCP, `WebMCP`, AG-UI) derivam dele.

pub(crate) mod entry;
pub(crate) mod store;
#[cfg(any(feature = "axum-adapter", test))]
pub(crate) mod validate;

pub use entry::RouteEntry;
pub use store::RouteRegistry;
#[cfg(any(feature = "axum-adapter", test))]
pub(crate) use validate::validate_entry;
