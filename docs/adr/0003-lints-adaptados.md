# 0003 — Lints adaptados e sincronia pendente

**Status:** aceita como divergência temporária em `router-auy` `0.1.0`. Dono `auy-router`;
validade até `v0.2`. Não é waiver silencioso: `lint.sync` e `toolchain.sync` permanecem `not_run`
com reason apontando para esta ADR.

## Gatilho

A adoção integral do template canônico de lints sobre um adaptador com macros, `axum` e testes de
compile-fail produziu cerca de 800 avisos. Corrigi-los no mesmo diff de publicação exigiria mudar
semântica de tipos públicos, mensagens de erro e golden de `trybuild`, sem gate que provasse a
equivalência. O diff de `0.1.0` precisa ser verificável; não pode depender de uma refatoração
de fundo.

## Pedido

Manter os níveis de `[workspace.lints]` alinhados ao template canônico, com exceções explícitas,
e registrar a divergência com dono, validade, risco residual e gatilho de reavaliação. Nenhuma
exceção é `#[allow]` local sem `reason`; todas são decisões de workspace documentadas aqui.

## População afetada

Mantenedores do crate, operadores que leem `./tools/verify.sh --json` e consumidores que confiam
na estabilidade de API e de mensagens de diagnóstico. Para o consumidor, a divergência não muda a
dependência: é risco de deriva interna, não contrato público.

## Oráculo

**Derivado** da política de lints do projeto (`project-guidelines/checklists/crate-ready.md` e
`project-guidelines/docs/07-estrutura.md`): níveis canônicos, limiares em `clippy.toml`, e toda
exceção com justificativa no diff. A razão é que lint serve de sinal; desligá-lo sem registro
transformaria falha em ruído.

## Contraexemplo

Um `Cargo.toml` com `unwrap_used = "allow"` global, `excessive-nesting-threshold = 20`, ou um
`#[allow(clippy::unwrap_used)]` sem `reason` em código de produção. Qualquer um deles deve falhar
em revisão: as únicas tolerâncias são as seis lints nomeadas abaixo e os limiares de `clippy.toml`.

## Alternativas reais

1. Migração big bang para o template canônico no diff de `0.1.0`. Rejeitada: os ~800 avisos
   exigiriam alterar semântica de API, texto de erro e `trybuild` ao mesmo tempo, sem baseline de
   `semver-checks` nem golden para provar que nada mudou para o consumidor.
2. Waiver por gate com `not_run` reclassificado como verde. Rejeitada: esconde divergência e
   transforma dívida em selo de pronto, exatamente o que o catálogo de gates proíbe.
3. `#[allow(...)]` por arquivo com `reason`. Rejeitada neste diff: a dispersão criaria uma segunda
   política de lint e não sobreviveria à refatoração dos avisos.

## Escolha

`[workspace.lints.clippy]` mantém seis allows além do bloco canônico:

- `missing_errors_doc`
- `missing_panics_doc`
- `missing_const_for_fn`
- `must_use_candidate`
- `return_self_not_must_use`
- `needless_pass_by_value`

`clippy.toml` mantém limiares adaptados: `allow-unwrap-in-tests`, `allow-expect-in-tests` e
`allow-panic-in-tests` habilitados (também `allow-print-in-tests` e
`allow-indexing-slicing-in-tests`), `excessive-nesting-threshold = 5` e
`max-fn-params-bools = 1`, com `msrv = "1.92"` como contrato. `rust-toolchain.toml` fixa `1.100`
com `clippy` e `rustfmt`, perfil `minimal`.

## Validade, risco residual e gatilho de reavaliação

- **Validade:** até `v0.2`. Depois disso, a divergência precisa ser removida ou reaceita em nova
  ADR.
- **Risco residual:** deriva de `lint.sync` e `toolchain.sync` — o hash comparado não é o do
  template canônico e o gate permanece `not_run`. A divergência é declarada, não falha silenciosa.
- **Reavaliação:** refatoração dos ~800 avisos com prova de equivalência, ou adoção do template
  canônico como política do crate.

## Consequência

- `./tools/verify.sh --json` imprime `lint.sync` e `toolchain.sync` como `not_run`, com dono
  `auy-router` e reason apontando para esta ADR; nenhum dos dois é contado como verde.
- Os gates de `fmt`, `clippy`, `clippy.min`, `example.build` e testes continuam executáveis e são a
  evidência de `0.1.0`.
- A lista de allows é superfície de manutenção, não de consumidor: mudanças nela não alteram a API
  publicada, mas exigem revisão desta ADR.

## Não provado

Que a remoção dos allows não mude comportamento observável, que os ~800 avisos tenham sido
refatorados, e que a comparação de hash com `project-guidelines/templates/` esteja executável neste
checkout.
