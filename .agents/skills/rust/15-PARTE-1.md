# 15 — Cargo em Profundidade — Parte 1

[Índice](15-cargo-deep.md)

---

## Cargo.toml Completo

```toml
[package]
name = "my_app"
version = "0.1.0"
edition = "2024"
rust-version = "1.85"
authors = ["Alice <alice@example.com>"]
description = "A brief description"
license = "MIT OR Apache-2.0"
license-file = "LICENSE"
readme = "README.md"
homepage = "https://example.com"
repository = "https://github.com/user/repo"
documentation = "https://docs.rs/my_app"
keywords = ["cli", "tool"]
categories = ["command-line-utilities"]
publish = false   # impede publish acidental
resolver = "2"
default-run = "my_app"  # qual binário rodar com cargo run
build = "build.rs"
links = "my_native_lib"
exclude = ["ci/", "*.png"]
include = ["src/**/*", "Cargo.toml"]
```

### Targets

```toml
[lib]
name = "my_lib"
path = "src/lib.rs"
crate-type = ["lib", "cdylib"]  # lib + shared library
doc = true
doctest = true
bench = true
test = true

[[bin]]
name = "cli"
path = "src/bin/cli.rs"
required-features = ["cli"]

[[example]]
name = "example1"
path = "examples/example1.rs"

[[test]]
name = "integration"
path = "tests/integration.rs"

[[bench]]
name = "benchmark"
harness = false  # desativa harness padrão
```

## Dependencies

```toml
[dependencies]
# Crates.io (semver caret por default)
serde = "1"                         # ^1.0.0
serde = "1.2"                       # ^1.2.0
serde = "=1.2.3"                    # exato
serde = "~1.2"                      # >=1.2.0, <1.3.0
serde = ">=1.0, <2.0"              # range

# Git
tokio = { git = "https://github.com/tokio-rs/tokio", branch = "master" }
my_crate = { git = "https://github.com/user/repo", rev = "abc123" }

# Path
local_dep = { path = "../local_dep" }

# Multiple sources (dev usa path, publish usa version)
my_crate = { path = "../my_crate", version = "0.1" }

# Platform-specific
[target.'cfg(windows)'.dependencies]
winapi = "0.3"

[target.'cfg(target_arch = "x86_64")'.dependencies]
special = "0.1"

# Renaming (package name different from dependency key)
serde_json = { package = "serde_json_alt", version = "1" }

# Optional
tokio = { version = "1", optional = true }

# Dev-only
[dev-dependencies]
criterion = "0.5"

# Build-only
[build-dependencies]
cc = "1"
```

### Resolver

```toml
[package]
resolver = "2"  # Edition 2021+, recomendado
```

| Resolver | Comportamento |
|----------|---------------|
| 1 (2015) | Unifica features entre targets |
| 2 (2021) | Features separados por target, build-deps não unificam |
| 3 (nightly) | MSRV-aware |

## Profiles

```toml
[profile.dev]
opt-level = 0           # sem otimização
debug = true            # símbolos completos
debug-assertions = true
overflow-checks = true
incremental = true      # compilação incremental
codegen-units = 256     # mais unidades = compilação mais rápida
lto = false
panic = "unwind"

# Novo em 1.99: profile "debug" built-in
# Preparação para transição do profile dev
# Atualmente idêntico ao dev
[profile.debug]
inherits = "dev"

[profile.release]
opt-level = 3           # -O3
debug = false
debug-assertions = false
overflow-checks = false
lto = "fat"             # link-time optimization
codegen-units = 1       # melhor otimização
strip = "symbols"       # remove símbolos
panic = "abort"         # binário menor (sem unwinding)
incremental = false

[profile.bench]
inherits = "release"    # herda de release
debug = 1               # line tables only

# Override por pacote
[profile.dev.package.'*']
opt-level = 2           # otimiza todas deps em dev

[profile.dev.package.serde]
opt-level = 3

# Build override (para build scripts)
[profile.dev.build-override]
opt-level = 3
```

> **Rust 1.99+**: Em CI (detectado pela env var `CI`), a compilação
> incremental é desabilitada por default para builds mais confiáveis.

## Build-dir e cache (1.100+)

Cargo separa **artefatos finais** (`target-dir`: bins, libs, docs) de
**intermediários** (`build-dir`: incremental, saídas de build scripts).
Por default ambos apontam para `target/`; para separar:

```toml
[build]
build-dir = "/tmp/build-cache"   # ou CARGO_BUILD_BUILD_DIR
target-dir = "target"
```

Na 1.100 o `build-dir` passou a aplicar o hash de configuração
(`--features`, profile, rustflags) no **diretório pai**, organizando por
etapa de build em vez de tipo de arquivo. Efeitos:

- builds com features diferentes não colidem mais no `build-dir`;
- compartilhar `build-dir` entre worktrees deixa de causar rebuilds
  espúrios;
- o layout é **interno e instável**: ferramentas devem localizar
  artefatos via `cargo build --message-format=json`, não assumindo
  `target/debug/deps/...`;
- scripts/CI que dependiam de workarounds antigos podem quebrar — ver
  `cargo#17287`.

Isso desbloqueia GC de cache, deduplicação/caching cross-workspace e
locking mais fino.

## Workspaces

```toml
# Cargo.toml (root)
[workspace]
members = [
    "crates/*",
    "tools/cli",
]
exclude = ["legacy"]
resolver = "2"
default-members = ["crates/app", "tools/cli"]

# Shared metadata
[workspace.package]
version = "0.1.0"
edition = "2024"
authors = ["Alice <alice@example.com>"]

[workspace.dependencies]
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["full"] }
thiserror = "2"

[workspace.lints]
rust.unsafe_code = "forbid"
```

```toml
# crates/app/Cargo.toml
[package]
name = "app"
version.workspace = true
edition.workspace = true

[dependencies]
serde.workspace = true
tokio.workspace = true
my_utils = { path = "../utils" }

# Rust 1.99+: Workspace members em edition 2024+ podem override
# default-features de dependência herdada (RFC 3945)
serde = { workspace = true, default-features = false }
```

## Features

```toml
[features]
default = ["std"]
std = []
serde = ["dep:serde"]
derive = []
full = ["std", "serde", "derive", "async"]

# Conditional dependencies
[dependencies]
serde = { version = "1", optional = true, features = ["derive"] }
tokio = { version = "1", optional = true, default-features = false }

# Weak dependencies (Edition 2021+)
# "rgb?/serde" = depende de rgb, mas não ativa rgb
```

```rust
// Feature gates
#[cfg(feature = "serde")]
impl Serialize for MyType {}

#[cfg(not(feature = "std"))]
extern crate alloc;
```

## Build Scripts

```rust
// build.rs
fn main() {
    // Gera cfg condicional
    println!("cargo::rustc-cfg=has_foo");

    // Adiciona link search path
    println!("cargo::rustc-link-search=/path/to/libs");

    // Link library
    println!("cargo::rustc-link-lib=static=foo");
    println!("cargo::rustc-link-arg=-Wl,-rpath,/path/to");

    // Re-run conditions
    println!("cargo::rerun-if-changed=src/ffi/wrapper.h");
    println!("cargo::rerun-if-env-changed=LLVM_CONFIG_PATH");

    // Link args
    println!("cargo::rustc-link-arg-bins=-static");
    println!("cargo::rustc-link-arg-tests=-lm");

    // Erros (build falha)
    println!("cargo::error=missing dependency: foo");

    // Generate code
    let out_dir = std::env::var("OUT_DIR").unwrap();
    std::fs::write(format!("{out_dir}/generated.rs"), "pub fn gen() {}").unwrap();
}

// cc crate para compilar C
fn main() {
    cc::Build::new()
        .file("src/c_code.c")
        .compile("my_c_code");
}
```

## Publishing

```bash
cargo login                              # autentica
cargo publish --dry-run                  # simula
cargo package --list                     # lista arquivos do .crate
cargo publish                            # publica
cargo yank --version 1.0.3               # remove da lista
cargo yank --version 1.0.3 --undo        # desfaz yank
cargo owner --add github:myorg:myrepo    # add owner
```

> **Rust 1.100**: `cargo install` usa por default o `Cargo.lock`
> embutido no `.crate`; `--locked` virou no-op.

