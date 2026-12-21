# Exemplo: Rust + Axum + htmx com HTTP/3 — Parte 1

[Índice](rust-axum-htmx-http3.md)

---

## Estrutura

```
rust-htmx-project/
├── docker-compose.yml
├── caddy/
│   ├── Dockerfile
│   └── Caddyfile
├── backend/
│   ├── Cargo.toml
│   ├── Dockerfile
│   └── src/
│       ├── main.rs
│       ├── routes.rs
│       ├── templates.rs
│       └── db.rs
├── static/
│   ├── css/
│   │   └── app.css
│   └── js/
│       └── htmx.min.js
├── templates/                 # Templates HTML com htmx (server-side rendering)
│   ├── base.html
│   ├── index.html
│   └── components/
└── prometheus/
    └── prometheus.yml
```

## 1. Caddyfile

```caddy
# ── Global ──────────────────────────────────────────────────
{
    email admin@example.com
    key_type ed25519

    servers {
        protocols h1 h2 h3               # HTTP/3 (QUIC)
        trusted_proxies static private_ranges
        trusted_proxies_strict

        timeouts {
            read_body   10s
            read_header 5s
            write       30s
            idle        120s
        }

        max_header_size 64KB             # Axum headers geralmente pequenos
    }

    ocsp_interval 30m

    metrics {
        per_host
    }
}

# ── APP ─────────────────────────────────────────────────────
*.rust-htmx.example.com, rust-htmx.example.com {
    # ── Arquivos estáticos (com cache agressivo) ──────────
    root * /var/www/static

    header {
        # htmx.js versionado é imutável
        ~\.(css|js|mjs)$ {
            Cache-Control "public, max-age=31536000, immutable"
        }
        ~\.(ico|svg|png|jpg|webp)$ {
            Cache-Control "public, max-age=31536000, immutable"
        }
        # HTML nunca em cache (server-side rendering dinâmico)
        ~\.html$ {
            Cache-Control "no-cache, no-store, must-revalidate"
        }

        # Security headers para htmx + Axum
        Strict-Transport-Security "max-age=63072000; includeSubDomains"
        X-Frame-Options "DENY"
        X-Content-Type-Options "nosniff"
        Referrer-Policy "strict-origin-when-cross-origin"

        # CSP compatível com htmx e HTMXBoost
        Content-Security-Policy "
            default-src 'self';
            script-src 'self' 'unsafe-inline';   # htmx usa inline handlers
            style-src 'self' 'unsafe-inline';
            img-src 'self' data:;
            connect-src 'self';
            form-action 'self';
            frame-ancestors 'none';
        "

        # htmx headers de segurança (impedir caching de respostas htmx)
        ~^/api/ {
            Cache-Control "no-store"
        }

        -Server
    }

    # ── Compressão (zstd + gzip) ──────────────────────────
    encode zstd gzip {
        minimum_length 256
        match {
            header Content-Type text/html*
            header Content-Type text/css*
            header Content-Type application/javascript*
            header Content-Type application/json*
            header Content-Type image/svg+xml*
        }
    }

    # ── Static Files ───────────────────────────────────────
    file_server {
        precompressed br zstd gzip
    }

    # ── Reverse Proxy para Axum ────────────────────────────
    handle_path /api/* {
        reverse_proxy backend:3000 {
            transport http {
                dial_timeout 3s
                read_timeout 30s
                write_timeout 30s
                response_header_timeout 30s
                keepalive 2m
                keepalive_idle_conns_per_host 64
            }

            header_up X-Real-IP {remote_host}
            header_up X-Request-ID {uuid}

            @error status 500 502 503 504
            handle_response @error {
                respond "{\"error\":\"internal\"}" {rp.status_code}
            }
        }
    }

    # ── Proxy para respostas htmx (HTML parcial) ─────────
    handle_path /htmx/* {
        reverse_proxy backend:3000 {
            transport http {
                dial_timeout 3s
                read_timeout 10s
                keepalive 2m
            }

            header_up HX-Request "true"
        }
    }

    # ── WebSocket (se necessário para htmx WebSocket) ────
    handle_path /ws/* {
        reverse_proxy backend:3000 {
            flush_interval -1
            stream_timeout 24h
        }
    }

    # ── Server-Sent Events (para htmx SSE) ──────────────
    handle_path /events/* {
        reverse_proxy backend:3000 {
            flush_interval -1
        }
    }

    # ── Health Check ───────────────────────────────────────
    handle /health {
        @shutting_down vars {http.shutting_down} true
        respond @shutting_down "shutting down" 503
        respond "ok" 200
    }

    # ── Logging ─────────────────────────────────────────────
    log {
        output file /var/log/caddy/access.log {
            roll_size 100mb
            roll_keep 14
        }
        format json
    }
}
```

## 2. Backend Rust (Axum + htmx)

### Cargo.toml

```toml
[package]
name = "rust-htmx-app"
version = "0.1.0"
edition = "2021"

[dependencies]
axum = { version = "0.7", features = ["macros", "ws"] }
tokio = { version = "1", features = ["full"] }
tower = "0.4"
tower-http = { version = "0.5", features = ["cors", "trace", "compression-gzip"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sqlx = { version = "0.7", features = ["runtime-tokio-rustls", "postgres", "uuid"] }
uuid = { version = "1", features = ["v4", "serde"] }
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
askama = "0.12"                    # Server-side templates
htmx = "0.1"                       # htmx response headers helpers
chrono = { version = "0.4", features = ["serde"] }
```

### src/main.rs

```rust
use axum::{
    extract::{Path, Query, State, WebSocketUpgrade, ws},
    http::StatusCode,
    response::{Html, IntoResponse, Json},
    routing::{get, post, delete},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

mod routes;
mod templates;
mod db;

#[derive(Clone)]
struct AppState {
    db: sqlx::PgPool,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env()
            .add_directive("rust_htmx_app=debug".parse().unwrap()))
        .json()
        .init();

    let db_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://app:password@db:5432/app".into());

    let pool = PgPoolOptions::new()
        .max_connections(50)
        .connect(&db_url)
        .await
        .expect("Failed to connect to database");

    sqlx::migrate!().run(&pool).await.unwrap();

    let state = Arc::new(AppState { db: pool });

    let app = Router::new()
        // ── htmx endpoints (retornam HTML parcial) ──────
        .route("/htmx/todos", get(routes::todo_list))
        .route("/htmx/todos", post(routes::todo_create))
        .route("/htmx/todos/:id", delete(routes::todo_delete))
        .route("/htmx/todos/:id/toggle", post(routes::todo_toggle))

        // ── API REST ────────────────────────────────────
        .route("/api/health", get(health))
        .route("/api/todos", get(routes::api_list_todos))
        .route("/api/todos", post(routes::api_create_todo))

        // ── Server-Sent Events ─────────────────────────
        .route("/events/updates", get(routes::sse_handler))

        // ── WebSocket ──────────────────────────────────
        .route("/ws/live", get(routes::ws_handler))

        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    tracing::info!("Axum listening on :3000");
    axum::serve(listener, app).await.unwrap();
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"status": "ok", "service": "rust-htmx"}))
}
```

### src/routes.rs

```rust
use axum::{
    extract::{Path, State, ws::{Message, WebSocket}},
    http::StatusCode,
    response::{Html, IntoResponse, Json, Sse},
    Form,
};
use futures::stream::Stream;
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use tokio_stream::wrappers::IntervalStream;
use tokio_stream::StreamExt;

use crate::templates;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateTodo {
    pub title: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Todo {
    pub id: uuid::Uuid,
    pub title: String,
    pub completed: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

// ── htmx: Lista de todos (HTML parcial) ─────────────────
pub async fn todo_list(
    State(state): State<Arc<AppState>>,
) -> Result<Html<String>, StatusCode> {
    let todos = sqlx::query_as::<_, Todo>(
        "SELECT id, title, completed, created_at FROM todos ORDER BY created_at DESC"
    )
    .fetch_all(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let html = templates::TodoList { todos }.render()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Html(html))
}

// ── htmx: Criar todo ────────────────────────────────────
pub async fn todo_create(
    State(state): State<Arc<AppState>>,
    Form(input): Form<CreateTodo>,
) -> Result<Html<String>, StatusCode> {
    if input.title.trim().is_empty() {
        return Err(StatusCode::UNPROCESSABLE_ENTITY);
    }

    let todo = sqlx::query_as::<_, Todo>(
        "INSERT INTO todos (id, title) VALUES ($1, $2) RETURNING id, title, completed, created_at"
    )
    .bind(uuid::Uuid::new_v4())
    .bind(&input.title)
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let html = templates::TodoItem { todo }.render()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    // htmx: retorna o HTML do item + HX-Trigger para refresh
    Ok(Html(html))
}

// ── htmx: Deletar todo ──────────────────────────────────
pub async fn todo_delete(
    State(state): State<Arc<AppState>>,
    Path(id): Path<uuid::Uuid>,
) -> StatusCode {
    sqlx::query("DELETE FROM todos WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await
        .map(|_| StatusCode::OK)
        .unwrap_or(StatusCode::NOT_FOUND)
}

// ── htmx: Toggle todo ──────────────────────────────────
pub async fn todo_toggle(
    State(state): State<Arc<AppState>>,
    Path(id): Path<uuid::Uuid>,
) -> Result<Html<String>, StatusCode> {
    let todo = sqlx::query_as::<_, Todo>(
        "UPDATE todos SET completed = NOT completed WHERE id = $1
         RETURNING id, title, completed, created_at"
    )
    .bind(id)
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::NOT_FOUND)?;

    let html = templates::TodoItem { todo }.render()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Html(html))
}

// ── API REST ────────────────────────────────────────────
pub async fn api_list_todos(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<Todo>>, StatusCode> {
    let todos = sqlx::query_as::<_, Todo>(
        "SELECT id, title, completed, created_at FROM todos ORDER BY created_at DESC"
    )
    .fetch_all(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(todos))
}

pub async fn api_create_todo(
    State(state): State<Arc<AppState>>,
    Json(input): Json<CreateTodo>,
) -> Result<(StatusCode, Json<Todo>), StatusCode> {
    let todo = sqlx::query_as::<_, Todo>(
        "INSERT INTO todos (id, title) VALUES ($1, $2) RETURNING id, title, completed, created_at"
    )
    .bind(uuid::Uuid::new_v4())
    .bind(&input.title)
    .fetch_one(&state.db)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok((StatusCode::CREATED, Json(todo)))
}

// ── Server-Sent Events ─────────────────────────────────
pub async fn sse_handler(
    State(state): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<String, Infallible>>> {
    let stream = IntervalStream::new(tokio::time::interval(Duration::from_secs(30)))
        .map(|_| Ok("data: heartbeat\n\n".to_string()));

    Sse::new(stream).keep_alive(
        axum::response::sse::KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("ping"),
    )
}

// ── WebSocket ──────────────────────────────────────────
pub async fn ws_handler(
    State(state): State<Arc<AppState>>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    ws.on_upgrade(|mut socket| async move {
        while let Some(Ok(msg)) = socket.recv().await {
            if let Message::Text(text) = msg {
                let _ = socket.send(Message::Text(
                    format!("Echo: {}", text)
                )).await;
            }
        }
    })
}
```

