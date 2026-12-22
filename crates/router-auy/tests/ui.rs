//! Um diagnóstico de compilação por invariante do contrato, mais um caso `pass`
//! para o caminho correto (macro curta e forma completa com política explícita).
//!
//! O conjunto de candidatos na mensagem do serde depende do grafo de features,
//! então o caso só roda com o adaptador (conjunto default). As mensagens são
//! do compilador: regenerar com `TRYBUILD=overwrite` quando o toolchain mudar.

#[cfg(feature = "axum-adapter")]
#[test]
fn contract_diagnostics() {
    let cases = trybuild::TestCases::new();
    cases.compile_fail("tests/ui/*.rs");
    cases.compile_fail("src/adapter/tests/ui/*.rs");
    cases.pass("tests/ui-pass/*.rs");
}
