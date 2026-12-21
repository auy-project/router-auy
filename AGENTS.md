# AGENTS.md — router-auy

Particularidades deste repositório. O guia do workspace (`../AGENTS.md`) continua valendo; este
arquivo só acrescenta o que é local.

- Um único produto publicável: `router-auy`, versão `0.1.0` herdada de `[workspace.package]`.
  Estado: preparado para publicação; tag `v0.1.0` pendente. Publicação por tag `v*`, com
  `cargo publish -p router-auy --locked` no ambiente `crates-io` do CI.
- `commons-auy = "0.1.1"` é dependência publicada: `path` acompanhado de `version` (docs/11).
  O CI usa `--locked` e declara explicitamente `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow`
  nos jobs que encontram a versão recém-publicada no registry.
- Features: `default = ["axum-adapter", "serve"]`; o núcleo compila com
  `--no-default-features`. `axum-adapter` traz axum/matchit/tokio/tower; `serve` habilita
  `axum/tokio` e `tokio/net`.
- Gate local: `./tools/verify.sh` (`--json`, `--strict`). `not_run` é dívida declarada, nunca verde.
- Limite de 500 linhas por arquivo editável, testes e documentação inclusive: `tools/check-file-length.sh` roda como gate `size.file_length` no `verify`; ADR 0012 registra a escolha.
- CSP inline é opção por rota: `csp = inline` emite `Csp::INLINE` sem nonce/hash em `script-src`; use `csp = CAMINHO` para declarar origem de terceiro. ADR 0013 registra o limite.
- Licença dual: `LICENSE-MIT` + `LICENSE-APACHE`; `CHANGELOG.md` acompanha a versão.
- Empacotamento: `include = ["/src", "/README.md", "/LICENSE-*", "/CHANGELOG.md"]`. Revisar com
  `cargo package --list` e `cargo publish --dry-run --locked` antes da tag.
- Lints herdadas do bloco canônico (`[lints] workspace = true`): não alterar `[workspace.lints.*]`
  sem sincronizar `project-guidelines/templates/lints.toml`.
- Sonar: propriedades versionadas, mas sem job no CI enquanto `SONAR_HOST_URL` não existir.
