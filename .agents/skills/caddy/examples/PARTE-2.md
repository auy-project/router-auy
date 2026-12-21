# Exemplo: Rust + Axum + htmx com HTTP/3 — Parte 2

[Índice](rust-axum-htmx-http3.md)

---

### src/templates.rs (Askama)

```rust
use askama::Template;
use crate::routes::Todo;

#[derive(Template)]
#[template(path = "base.html")]
pub struct Base {
    pub title: String,
    pub content: String,
}

#[derive(Template)]
#[template(path = "todo_list.html")]
pub struct TodoList {
    pub todos: Vec<Todo>,
}

#[derive(Template)]
#[template(path = "todo_item.html")]
pub struct TodoItem {
    pub todo: Todo,
}
```

### templates/todo_list.html (htmx)

```html
<ul id="todo-list" class="space-y-2">
{% for todo in todos %}
    {% include "todo_item.html" %}
{% endfor %}
</ul>
{% if todos.is_empty() %}
<p class="text-gray-500" id="empty-state">Nenhum item pendente.</p>
{% endif %}
```

### templates/todo_item.html

```html
<li id="todo-{{ todo.id }}" class="flex items-center gap-3 p-3 bg-white rounded-lg shadow-sm
    {% if todo.completed %}opacity-60{% endif %}">

    <input type="checkbox"
           hx-post="/htmx/todos/{{ todo.id }}/toggle"
           hx-target="#todo-{{ todo.id }}"
           hx-swap="outerHTML"
           {% if todo.completed %}checked{% endif %}
           class="w-5 h-5 cursor-pointer">

    <span class="flex-1 {% if todo.completed %}line-through text-gray-400{% endif %}">
        {{ todo.title }}
    </span>

    <button hx-delete="/htmx/todos/{{ todo.id }}"
            hx-target="#todo-{{ todo.id }}"
            hx-swap="delete"
            hx-confirm="Remover item?"
            class="text-red-500 hover:text-red-700 px-2">
        ✕
    </button>
</li>
```

## 3. Dockerfile (Rust multi-stage)

```dockerfile
# ---- Builder ----
FROM rust:1.80-slim-bookworm AS builder

RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs
RUN cargo build --release 2>/dev/null || true

COPY . .
RUN touch src/main.rs
RUN cargo build --release

# ---- Runtime ----
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/rust-htmx-app /usr/local/bin/app

# Template dir
COPY templates/ /app/templates/

EXPOSE 3000

HEALTHCHECK --interval=10s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:3000/api/health || exit 1

CMD ["app"]
```

## 4. Dockerfile (Caddy)

```dockerfile
FROM caddy:builder AS builder
RUN xcaddy build \
    --with github.com/caddy-dns/cloudflare

FROM caddy:latest
COPY Caddyfile /etc/caddy/Caddyfile
COPY static/ /var/www/static/

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:2019/config/ || exit 1
```

## 5. Docker Compose

```yaml
version: "3.8"

services:
  caddy:
    build:
      context: .
      dockerfile: caddy/Dockerfile
    ports:
      - "80:80"
      - "443:443"
      - "443:443/udp"
    volumes:
      - caddy_data:/data
      - caddy_config:/config
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - ./static:/var/www/static:ro
    restart: unless-stopped
    cap_add:
      - NET_ADMIN
    networks:
      - frontend
    depends_on:
      backend:
        condition: service_healthy

  backend:
    build:
      context: ./backend
      dockerfile: Dockerfile
    expose:
      - "3000"
    restart: unless-stopped
    networks:
      - backend
    environment:
      - DATABASE_URL=postgres://app:${DB_PASSWORD}@db:5432/app
      - RUST_LOG=rust_htmx_app=debug,tower_http=info
    depends_on:
      db:
        condition: service_healthy
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost:3000/api/health"]
      interval: 15s
      timeout: 3s
      retries: 5
      start_period: 10s

  db:
    image: postgres:16-alpine
    volumes:
      - postgres_data:/var/lib/postgresql/data
    restart: unless-stopped
    networks:
      - backend
    environment:
      POSTGRES_DB: app
      POSTGRES_USER: app
      POSTGRES_PASSWORD: ${DB_PASSWORD}
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U app -d app"]
      interval: 10s
      timeout: 3s
      retries: 5

  prometheus:
    image: prom/prometheus:latest
    volumes:
      - ./prometheus/prometheus.yml:/etc/prometheus/prometheus.yml
      - prometheus_data:/prometheus
    ports:
      - "9090:9090"
    networks:
      - frontend
    restart: unless-stopped
    command:
      - '--config.file=/etc/prometheus/prometheus.yml'
      - '--storage.tsdb.path=/prometheus'
      - '--storage.tsdb.retention.time=15d'

volumes:
  caddy_data:
  caddy_config:
  postgres_data:
  prometheus_data:

networks:
  frontend:
    driver: bridge
  backend:
    driver: bridge
    internal: true
```

## 6. Prometheus Config

```yaml
# prometheus/prometheus.yml
global:
  scrape_interval: 10s

scrape_configs:
  - job_name: 'caddy'
    static_configs:
      - targets: ['caddy:2019']

  - job_name: 'backend'
    static_configs:
      - targets: ['backend:3000']
```

## 7. .env

```bash
DB_PASSWORD=changeme_in_production
```

## 8. Migrations SQL

```sql
-- backend/migrations/001_create_todos.sql
CREATE EXTENSION IF NOT EXISTS "uuid-ossp";

CREATE TABLE IF NOT EXISTS todos (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    title TEXT NOT NULL,
    completed BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_todos_created_at ON todos(created_at DESC);
```

## 9. Performance Tuning (Rust + Axum)

### Axum (no backend)

- `max_connections=50` no pool SQLx — ajustar conforme CPU/memória disponível
- `tokio` runtime multi-threaded (default)
- `tower-http` TraceLayer + CorsLayer com overhead mínimo
- Compressão já feita pelo Caddy; backend não precisa comprimir

### Caddy

- HTTP/3 via QUIC: UDP 443 exposto
- `flush_interval -1` para SSE (Server-Sent Events)
- `flush_interval -1` para WebSocket streaming
- Static files com `precompressed` e cache `immutable`
- CSP restritiva compatível com htmx

## 10. Deploy

```bash
# Build otimizado (Rust demora na primeira vez)
docker compose build --parallel

# Start
docker compose up -d

# Ver logs
docker compose logs -f caddy backend

# Testar HTTP/3
curl --http3 -I https://rust-htmx.example.com

# Testar htmx endpoint
curl -H "HX-Request: true" https://rust-htmx.example.com/htmx/todos

# Testar API
curl https://rust-htmx.example.com/api/todos

# Reload Caddy
docker compose exec caddy caddy reload --config /etc/caddy/Caddyfile

# Benchmark (via hey/wrk)
hey -n 10000 -c 100 https://rust-htmx.example.com/api/health
```

## 11. Arquitetura htmx + Axum

```
Browser ──HTTPS/3──► Caddy ──HTTP/1.1──► Axum (Rust)
                         │
                         ├── /static/*  →  file_server (precompressed)
                         ├── /htmx/*    →  reverse_proxy (HTML parcial)
                         ├── /api/*     →  reverse_proxy (JSON REST)
                         ├── /ws/*      →  reverse_proxy (WebSocket)
                         └── /events/*  →  reverse_proxy (SSE)
```

**Fluxo htmx típico:**
1. Browser carrega página → Caddy serve HTML estático (ou Axum renderiza com Askama)
2. Usuário clica → htmx dispara request para `/htmx/*`
3. Caddy proxy para Axum → processa → retorna HTML parcial
4. htmx substitui DOM com a resposta → zero JS escrito manualmente
