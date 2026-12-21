# 15 — Cargo em Profundidade — Parte 2

[Índice](15-cargo-deep.md)

---

## Dependency cooldowns (`min-publish-age`, 1.100+)

Versões maliciosas costumam ser detectadas em horas/dias. O resolver
pode ignorar versões novas por um período:

```toml
# .cargo/config.toml
[registry]
global-min-publish-age = "3 days"
```

```console
$ cargo update
     Locking 2 packages to highest compatible version as of min-publish-age
      Adding cc v1.11.0 (available: v1.18.0, published 3 hours ago)
```

- Só afeta versões **novas**: o que já está no `Cargo.lock` é mantido.
- `resolver.incompatible-publish-age` controla o comportamento
  (`deny` default; `allow` ignora o cooldown).
- Override pontual:
  `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow cargo update clap --precise 4.6.9`
  (a versão fica gravada no lock).
- Por registry: `registries.<name>.min-publish-age`; aceita `"0"` e
  `"N seconds|minutes|hours|days|weeks|months"`.
- `cargo install` **ignora** o cooldown (crate e dependências); pine
  `cargo install foo@1.2.3` se precisar.
- Registries sem `pubtime` no índice nunca são seguradas.
- É redução de janela, não defesa completa: continue revisando updates
  e usando `cargo audit`/`cargo deny`.

## Config (.cargo/config.toml)

```toml
# ~/.cargo/config.toml ou .cargo/config.toml no projeto

[alias]
c = "check"
b = "build"
r = "run"
t = "test"
cl = "clippy"

[build]
jobs = 4
rustc-wrapper = "sccache"
target-dir = "/tmp/cargo-targets"
incremental = true

[target.x86_64-unknown-linux-gnu]
linker = "clang"
rustflags = ["-C", "target-cpu=native"]

[env]
RUST_LOG = "debug"

[http]
proxy = "http://proxy:8080"
timeout = 30

[net]
git-fetch-with-cli = true
offline = true

[term]
quiet = false
verbose = true
color = "auto"

[registries.my-registry]
index = "https://my-registry.com/index"
token = "..."

[registry]
default = "my-registry"

[source.crates-io]
replace-with = "mirror"

[source.mirror]
registry = "https://mirror.example.com/cargo"
```

> **Rust 1.100**: chaves `[target]` com `.` no nome (ex.:
> `thumbv8m.main-none-eabihf`) precisam de aspas:
> `[target."thumbv8m.main-none-eabihf"]`. A forma sem aspas ainda
> funciona para os targets atuais, mas emite future-incompatibility
> warning.

### Config via CLI

```bash
cargo build --config 'build.jobs=8'
cargo run --config 'registries.my-registry.index="https://..."'
cargo test --config /path/to/config.toml
```

## Environment Variables

```bash
# Lidas pelo Cargo
CARGO_HOME=~/.cargo
CARGO_TARGET_DIR=/tmp/target
RUSTFLAGS="-C target-cpu=native"
RUSTC_WRAPPER=sccache
CARGO_INCREMENTAL=1

# Setadas para o build
CARGO_MANIFEST_DIR=/project
CARGO_PKG_VERSION=0.1.0
CARGO_PKG_NAME=my_app
CARGO_CRATE_NAME=my_app
CARGO_BIN_NAME=cli
OUT_DIR=/project/target/debug/build/my_app-abc/out
TARGET=x86_64-unknown-linux-gnu
HOST=x86_64-unknown-linux-gnu
NUM_JOBS=8
OPT_LEVEL=0
DEBUG=true
PROFILE=debug
```

## Lints

```toml
[lints.rust]
unsafe_code = "forbid"
missing_docs = "warn"
unused_imports = "deny"
clippy::pedantic = "warn"
clippy::unwrap_used = "deny"
clippy::expect_used = "deny"
clippy::panic = "deny"

# Workspace-level
[workspace.lints]
rust.unsafe_code = "forbid"

# Lints do próprio Cargo (1.100+)
[lints.cargo]
unused_dependencies = "deny"
```

### Cargo lints (1.100+)

Além de `rustc`/Clippy, o Cargo tem lints próprios, controlados por
`[lints.cargo]` (mesmas prioridades de `[lints]`):

| Lint | Grupo | Default | O que faz |
|---|---|---|---|
| `unused_dependencies` | style | warn | dependência que nenhum target usa |
| `unused_workspace_dependencies` | suspicious | warn | entrada de `[workspace.dependencies]` não usada |
| `unused_workspace_package_fields` | suspicious | warn | campo de `[workspace.package]` não herdado |
| `missing_lints_inheritance` | suspicious | warn | workspace tem `workspace.lints` mas o crate não usa `[lints] workspace = true` |
| `blanket_hint_mostly_unused` | suspicious | warn | `hint-mostly-unused` aplicado a `package."*"` |
| `manual_readme` | pedantic | allow | `package.readme` redundante |

Limitações de `unused_dependencies` (evita caçar falso positivo):

- só roda quando todos os targets que podem usar aquela tabela são
  compilados;
- `cargo check` cobre `[dependencies]` e `[build-dependencies]`;
- `cargo check --bin foo` **não** checa `[dependencies]` (outro bin pode
  usá-las); `[dev-dependencies]` nunca é checada;
- `path` dependencies só são checadas quando são o pacote selecionado;
- depender de uma transitiva só para ativar feature gera falso positivo
  — mova para `[target."cfg(false)".dependencies]`.

Herança em workspace:

```toml
# raiz
[workspace.lints.cargo]
unused_dependencies = "warn"

# membro
[lints]
workspace = true
```

## Boas Práticas (Cargo)

1. **Commit `Cargo.lock`** para aplicações (não para bibliotecas)
2. **`rust-version`** no Cargo.toml para MSRV claro
3. **`publish = false`** para apps internos
4. **Workspaces** para monorepos — dependências compartilhadas
5. **`resolver = "2"`** sempre (Edition 2021+)
6. **Features `default` mínimas** — não force dependências extras
7. **`dep:` prefix** para features que expõem dependências opcionais
8. **`[lints]` no workspace** para consistência
9. **`cargo deny`** para auditoria de licenças e segurança
10. **`[profile.release]` otimizado** — LTO, strip, codegen-units=1
11. **`[lints.cargo]`** para pegar dependências não usadas sem `cargo-udeps`
12. **`min-publish-age`** para cooldown de supply chain
