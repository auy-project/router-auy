#!/usr/bin/env bash
# Gate único de pronto deste módulo: forma, lints e provas.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
cargo test --no-default-features
