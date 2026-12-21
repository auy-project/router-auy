//! Expansão de `#[route]`: impls de contrato e montagem tipada.

mod emit;
mod expand;
mod fields;
mod policy;
mod uri;

#[cfg(test)]
mod tests;

pub(crate) use self::expand::expand;
