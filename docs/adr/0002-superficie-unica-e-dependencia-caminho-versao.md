# 0002 — Superfície única de publicação e dependência por caminho+versão

**Status:** aceita para `router-auy` `0.1.0`; superada em `0.2.0` pela [ADR 0004](0004-superficie-v2-atributos.md). Publicação não executada nesta sessão.

## Gatilho

O consumidor precisa de uma resposta curta para "qual versão instalo?". Um grafo de crates
internos, ou uma dependência de caminho sem versão, obriga o consumidor a conhecer a topologia do
repositório e é rejeitado pelo crates.io no upload.

## Pedido

Publicar um único crate, `router-auy`, na versão `0.1.0`. A dependência de `commons-auy` é
declarada com `path` para desenvolvimento local **e** `version` para o registro:
`commons-auy = { path = "../commons-auy", version = "0.1.1" }`. Não há crates internos do router,
nem ordem folha → raiz dentro dele; `commons-auy` precisa existir no registro antes do upload do
router.

## População afetada

Consumidores do adaptador `axum`, mantenedores do manifesto e o operador da publicação. Para o
consumidor, muda apenas uma linha de dependência; para o operador, um manifesto e um upload.

## Oráculo

**Derivado** da política de publicação e SemVer do projeto: toda dependência `path`/`git` no grafo
publicado tem `version`, e `0.y.z` trata cada `y` como fronteira de compatibilidade
(`project-guidelines/docs/11-publicacao-semver.md`). A razão é que a versão promete conteúdo
imutável; nenhuma topologia local pode vazar para essa promessa.

## Contraexemplo

Um `Cargo.toml` que instrui `router-auy-core` por caminho, uma dependência
`commons-auy = { path = "../commons-auy" }` sem `version`, ou um `cargo package` que só passa
depois de publicar um módulo interno do router: todos devem falhar em revisão.

## Alternativas reais

1. Publicar `router-auy-core`, `router-auy-axum` e `router-auy` na ordem folha → raiz. Rejeitada:
   expõe a topologia, multiplica versões e docs.rs e exige espera pelo índice.
2. Dependência de caminho sem `version` e upload de um agregado. Rejeitada: o crates.io rejeita e
   o consumidor não consegue resolver a dependência.
3. Achatar o contrato em `router-auy` e abandonar `commons-auy`. Rejeitada: duplica regras já
   publicadas e cria segunda verdade para `Visibility`, telemetria e diagnóstico.

## Escolha

Um manifesto, uma versão (`0.1.0`), um comando de upload:
`cargo publish -p router-auy --locked`, depois de `commons-auy 0.1.1` estar no registro. O
procedimento completo, incluindo tag e owners, está em [`../ops/README.md`](../ops/README.md).

## Consequência

- O consumidor declara `router-auy = "0.1.0"`; não há outra dependência do router para expor.
- `api.semver` começa sem baseline publicado: a primeira versão é a referência, e a ausência de
  baseline não autoriza quebra silenciosa.
- `0.1.0` é imutável depois do upload; correção sai em `0.1.1`, quebra de API em `0.2.0`.

## Não provado

Que o upload aconteceu, que o índice do crates.io já indexou o crate, que o baseline de
`semver-checks` existe e que os owners de time foram configurados. Nada disso foi medido nesta
sessão.

## Gatilho de reavaliação

Exigência real de versionar um módulo do router em ritmo independente, ou consentimento explícito
do consumidor para publicação independente de um adaptador interno.

## Emenda 0.2.0

A superfície v2 passa a ter dois crates do router no grafo publicado, ambos com `version` e
`publish = ["crates-io"]`: `router-auy-macros` (ponte proc-macro com parser/codegen no módulo
privado `codegen`) e `router-auy` (superfície). A ordem de publicação é folha → raiz:
`commons-auy` → `router-auy-macros` → `router-auy`. O consumidor continua declarando só
`router-auy`; o companion existe para reexport e não é dependência direta recomendada.
