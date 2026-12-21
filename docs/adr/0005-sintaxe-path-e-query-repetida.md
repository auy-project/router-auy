# 0005 — Sintaxe `:id` em macro e querystring com valor repetido

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

A forma Hono `/entry/:id/comment/:commentId` e `c.req.queries('tags')` é mais curta que a
cerimônia de `0.1.0`. Ao mesmo tempo, `Ctx::query::<T>()` usa `axum::extract::Query`, e
`serde_urlencoded` recusa `?tags=A&tags=B` em `Vec<String>` (`invalid type: string "A", expected a
sequence`), observado neste diff.

## Pedido

Aceitar `:id` no `#[route]` e expor `Ctx::queries(name)` devolvendo valores tipados de uma chave
repetida, com ausência = vetor vazio e valor inválido = `RouteError::InvalidRequest`.

## População afetada

Integrador que vem de Hono/FastAPI e pessoa usuária de filtros multi-valor (`tags=A&tags=B`). Para
o integrador, a captura deixa de exigir newtype manual; para a pessoa usuária, o filmulti-valor
deixa de ser truncado para um único valor.

## Oráculo

**Derivado** de `route.typed.params`, `route.link.internal_only` e de
`project-guidelines/docs/09-ergonomia.md`: ergonomia decide o empate, mas não derrota a fonte
única de path nem a recusa de string não tipada como autoridade.

## Contraexemplo

Roteador regex próprio em runtime, interpolação manual de `:id` em URL gerada, ou
`ctx.queries("tags")` devolvendo só `A` de `?tags=A&tags=B`.

## Alternativas reais

1. Rejeitar `:id` e obrigar `{id}` desde o início. Rejeitada: custo de descoberta alto para quem
   já usa a sintaxe colon; não melhora nenhuma invariante.
2. Implementar matcher/parser próprio no adaptador. Rejeitada: cria segundo roteador e fere
   `axum`/`matchit` como fonte única.
3. Usar `Vec<(String, String)>` com `serde_urlencoded` e filtrar depois. Rejeitada: materializa o
   mapa inteiro por requisição quando só uma chave é necessária.

## Escolha

O proc-macro traduz `:id` para `{id}` e gera `PathParams::PATH` com a forma do `matchit`, mantendo
`to_uri()` como única formatação de URI reversa. A invariante passa a se chamar
`route.no_runtime_path_compiler`: nenhum parser/roteador novo em runtime; a tradução existe só em
macro e o resultado é um literal que o `axum` já entende.

`Ctx::queries` usa `form_urlencoded::parse` diretamente sobre a query da URI, com decodificação
percentual, e converte cada valor para `T: FromStr`. A ordem da query é preservada.

## Consequência

- `:commentId` vira `{commentId}`; a macro injeta `#[serde(rename_all = "camelCase")]` quando há
  captura com maiúscula, para que o campo Rust `comment_id` continue idiomático.
- Nenhuma rota ganha regex, converter ou captura opcional em runtime.
- `route.no_path_compiler` em documentos antigos é substituído por
  `route.no_runtime_path_compiler`; a integridade do link continua em `PathParams::to_uri()`.
- UI tests cobrem captura órfã, captura duplicada e número inválido em `queries`.

## Não provado

Que a tradução em macro cobre casos exóticos de escaping além dos literais declarados; nenhum
recurso de regex é aceito. Ausência de alocação por requisição depende de medição, não desta ADR.

## Gatilho de reavaliação

Necessidade medida de captura com regex, catch-all ou caminho construído em runtime; aí a mudança
volta ao plano de ADR antes de qualquer código.
