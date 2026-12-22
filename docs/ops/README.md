# Operação e publicação — `router-auy` `0.5.0`

**Estado:** `0.2.0` e `0.2.1` foram publicadas no crates.io em 2026-12-21, `0.3.0` e `0.4.0` em
2026-12-22; `0.5.0` é esta árvore, identificada pela tag `v0.5.0`, e o upload é feito pelo job de
tag do CI. O consumidor
declara apenas `router-auy`; `router-auy-macros` é o companion que contém o parser e o codegen em
módulo privado, publicado antes da superfície e nunca recomendado como dependência direta.
`commons-auy 0.1.1` já está no registry.

Enquanto `router-auy-macros 0.5.0` não estiver no registry, os gates `pkg.check` e `pkg.dry_run`
são `not_run` (dono `release`); os comandos abaixo são o procedimento, não um resultado medido.

## Dono

`auy-router` é o dono do gate e da crate (`MODULE.md`). O upload é feito por owner de time do
repositório — não por conta pessoal — e o token fica em secret do runner; nunca em `Cargo.toml`,
`.cargo/config.toml`, log ou histórico de shell.

## 1. Verificar

```sh
./tools/verify.sh
./tools/verify.sh --json
cargo test --workspace --all-features --locked
cargo test --workspace --no-default-features --locked
```

O catálogo é a verdade: `pass`/`fail` saem da execução; `not_run` tem dono e `required_at`.
`--strict` promove `not_run` a falha e não é usado como selo de pronto. `size.file_length` e
`doc.structure` (incluindo `README.md` ≤ 60 linhas) fazem parte do catálogo.

## 2. Empacotar e ensaiar

```sh
# folha: não depende de crate interna não publicada
cargo package --list -p router-auy-macros --locked
cargo package -p router-auy-macros --locked
cargo publish --dry-run -p router-auy-macros --locked

# raiz: só depois de router-auy-macros 0.5.0 estar indexado
cargo package --list -p router-auy --locked
cargo package -p router-auy --locked
cargo publish --dry-run -p router-auy --locked
```

Revise cada `.crate`: sem `target/`, segredo, `.env`, golden ou artefato grande. O tarball extraído
precisa compilar; `--locked` é obrigatório no release. `commons-auy 0.1.1` está em quarentena de
7 dias até 2026-12-26; antes disso, use `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` como
exceção explícita, não como config versionada.

## 3. Tag

```sh
git tag -a v0.5.0 -m v0.5.0 && git push origin v0.5.0
```

A tag protegida `v*` dispara o job de publicação do CI. Não publique localmente a mesma tag: isso
tentaria upload duplicado.

## 4. Publicar

```sh
# no job de tag v*, com CARGO_REGISTRY_TOKEN em secret:
cargo publish -p router-auy-macros --locked
# aguardar o índice entre uma e outra
cargo publish -p router-auy --locked
```

Se o upload falhar no meio, corrija e publique versão nova; não reescreva `0.5.0`.

## 5. Owners de release

```sh
cargo owner --list router-auy
cargo owner --list router-auy-macros
cargo owner --add github:auy-project:<time> router-auy
cargo owner --add github:auy-project:<time> router-auy-macros
```

Comandos declarados, não executados nesta sessão. Owner de time garante continuidade; time publica
e faz yank, mas não gerencia owners. Yank esconde versão quebrada de novas resoluções: não é
deleção nem substituto de correção.

## Não fazer

- Publicar sem `cargo package --list`, `cargo package`, `--dry-run`, changelog fechado e árvore
  limpa; `--allow-dirty` só em ensaio local com intenção declarada.
- Reutilizar versão já publicada para corrigir conteúdo, ou incrementar PATCH para quebra de API.
- Publicar `router-auy` antes de `router-auy-macros 0.5.0` estar no registry.
- Apresentar o companion de macros como dependência recomendada ao consumidor.
- Editar `index.json`, golden ou sidecar à mão.
