//! Um diagnóstico de compilação por invariante do contrato.
//!
//! O conjunto de candidatos na mensagem do serde depende do grafo de features,
//! então o caso só roda com o adaptador (conjunto default). As mensagens são
//! do compilador: regenerar com `TRYBUILD=overwrite` quando o toolchain mudar.

#[cfg(feature = "axum-adapter")]
#[test]
fn contract_diagnostics() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/*.rs");
}
