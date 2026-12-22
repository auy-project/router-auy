# AGENTS.md — router-auy

Particularidades deste repositório. O guia do workspace (`../AGENTS.md`) continua valendo; este
arquivo só acrescenta o que é local.

- Um único produto publicável: `router-auy`, versão `0.5.0` herdada de `[workspace.package]`.
  Estado: `0.2.0`, `0.2.1`, `0.3.0` e `0.4.0` publicados; `0.5.0` é a árvore da tag `v0.5.0`, cujo job de
  CI publica no crates.io. Publicação por tag `v*`, com `cargo publish -p router-auy-macros --locked` e depois
  `cargo publish -p router-auy --locked` no ambiente `crates-io` do CI.
- `commons-auy = "0.1.1"` é dependência publicada do registry. O CI usa `--locked` e declara
  explicitamente `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow` nos jobs que encontram a versão
  recém-publicada.
- Features: `default = ["axum-adapter", "serve"]`; o núcleo compila com
  `--no-default-features`. `axum-adapter` traz axum/matchit/tokio/tower; `serve` habilita
  `axum/tokio` e `tokio/net`.
- Gate local: `./tools/verify.sh` (`--json`, `--strict`). `not_run` é dívida declarada, nunca verde.
- Limite de 500 linhas por arquivo editável, testes e documentação inclusive: `tools/check-file-length.sh` roda como gate `size.file_length` no `verify`; ADR 0012 registra a escolha.
- CSP inline é opção por rota: `csp = inline` emite `Csp::INLINE` sem nonce/hash em `script-src`; use `csp = CAMINHO` para declarar origem de terceiro. ADR 0013 registra o limite.
- Licença dual: `LICENSE-MIT` + `LICENSE-APACHE`; `CHANGELOG.md` acompanha a versão.
- Empacotamento: revisar com `cargo package --list` e `cargo publish --dry-run --locked` antes de
  publicar o companion; no estado local ambos seguem `not_run` enquanto `router-auy-macros 0.5.0` não
  estiver no registry.
- Lints herdadas do bloco canônico (`[lints] workspace = true`): não alterar `[workspace.lints.*]`
  sem sincronizar `project-guidelines/templates/lints.toml`.
- Sonar: propriedades versionadas, mas sem job no CI enquanto `SONAR_HOST_URL` não existir.
