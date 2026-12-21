# Exemplo: Rust + Axum + htmx com HTTP/3

Stack moderna: **Rust** (Axum) + **htmx** + **SQLx/PostgreSQL** + **Caddy HTTP/3**.

Arquitetura: Caddy faz terminação TLS/QUIC, proxy reverso para o backend Rust, e serve arquivos estáticos. htmx roda no frontend com mínima JS.

Este arquivo é o índice; o conteúdo técnico integral está dividido nas duas partes abaixo, na ordem original.

## Partes

1. [PARTE-1 — Estrutura, Caddyfile e backend Rust até src/routes.rs](PARTE-1.md)
2. [PARTE-2 — Templates Askama/htmx, Dockerfiles, Compose, Prometheus, deploy e arquitetura](PARTE-2.md)

---
