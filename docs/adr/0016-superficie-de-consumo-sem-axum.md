# 0016 — Superfície de consumo sem axum

**Status:** aceita para `router-auy` `0.2.1`.

## Gatilho

O README mínimo e os exemplos obrigavam o consumidor a escrever
`axum::response::Response::new(axum::body::Body::empty())` e `use axum::extract::Request`; ler o
estado do app exigia `ctx.extension::<State<S>>()`, e `Ctx::body_stream`,
`Asset::document_response`, `untrusted_file` e `multipart` expunham tipos do `axum`. Quem declarava
só `router-auy` precisava adicionar `axum = "0.8"` e importar o adaptador apenas para compilar um
handler.

## Invariante

O consumidor escreve handler, middleware, estado, `Project` e montagem usando apenas `router_auy`.
O adaptador continua sobre `axum`; os aliases `Body`, `Request` e `Response` apontam para os mesmos
tipos canônicos (`axum::body::Body`, `http::Request` e `http::Response`), sem `Response` própria nem
`IntoResponse` paralelo. `Ctx::state::<S>()` lê o estado montado pelo tipo exato; tipo divergente
devolve `None`. `Ctx::body_stream()` devolve `BodyStream`, que entrega frames com `.next().await` e
implementa `futures_core::Stream`.

## Escolha

- `adapter` declara `Body`, `Request` (`http::Request<T = Body>`) e
  `Response<T = Body> = http::Response<T>`, reexporta `BodyStream` e importa `http` diretamente nas
  assinaturas públicas.
- Novo módulo `router_auy::response`, sob `axum-adapter`, oferece `empty`, `text` e `html`, todos
  `#[must_use]`; `text` e `html` inserem `Content-Type` UTF-8 estático. Sem `handler_cache`, a
  política da rota continua dona do `Content-Type`, então a rota declara `content_type` compatível.
- `Ctx` ganha `state::<S>()` e `header(name)`; `extension::<T>()` permanece para extensões de
  middleware. `BodyStream` encapsula `BodyDataStream`; erro de transporte vira
  `RouteError::InvalidRequest { reason: "stream do corpo inválido" }`.
- `untrusted_file` e `Asset::document_response` devolvem `Response`; `multipart` reexporta
  `MultipartError`, mantém `MultipartStream`/`Field` e documenta-se como stream multipart do router.
- O prelude exporta `Body`, `BodyStream`, `Request`, `Response`, `response`, `Bytes`, `Parts`,
  `HeaderMap`, `HeaderName`, `HeaderValue`, `Method`, `StatusCode` e `Uri`.
- Saída tipada não ganha construtor novo: continua `output = T` com `Project` (`Redirect`,
  `Teapot`).

## Consequência

- Invariante `route.ctx.state_typed` registrado em `MODULE.md`; `tests/consumer_surface.rs` cobre
  estado, headers, params, query, cookie, `form`, `bytes`, multipart, `/surface`, `/empty` e `/view`
  sem `axum::`; teste unitário cobre `response::{empty, text, html}`.
- README, USAGE, SKILL, `llms*.txt` e `examples/minimal.rs` não citam `axum::` nem dependem de
  `axum =`; prosa normativa e interna aceita citar `axum` como implementação.
- `--no-default-features` continua sem `adapter`, `response`, `Ctx` e `futures-core`; a feature
  `axum-adapter` mantém o nome e passa a incluir `dep:futures-core`.

## Oráculo

**Derivado** da separação entre contrato e adaptador: os tipos já são `http::Request`,
`http::Response` e `axum::body::Body`; nomeá-los pelo router e expor os construtores é projeção de
superfície, não tipo paralelo.

## Contraexemplo

- `Response` própria ou trait `IntoResponse` paralela: proibidos pelo contrato e mudam o tipo de
  resposta.
- Consumidor obrigado a declarar `axum` para compilar o handler mínimo.
- Reexportar apenas o caminho `axum` e deixar o consumidor importá-lo: o nome do adaptador segue no
  código de consumo e `State`/`BodyDataStream` continuam sem equivalente do router.

## Alternativa real

Reexportar `axum` sob o namespace do router (ex.: `router_auy::axum::...`). Rejeitada: mantém o
vocabulário do adaptador no código do consumidor e não resolve o estado nem o stream sem tipos do
`axum`.

## Não provado

Consumidores externos fora do workspace e camadas `tower` que manipulam `Request<Body>` diretamente.

## Gatilho de reavaliação

Consumidor precisar de construtor de resposta além de `empty`, `text` e `html` (por exemplo,
stream ou `bytes`), ou de outra capacidade `futures_core` no `BodyStream`.
