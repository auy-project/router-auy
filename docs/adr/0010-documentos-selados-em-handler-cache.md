# 0010 — Documentos selados em `HANDLER_CACHE`

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

O `fire-test` servia `index.html` e páginas soltas como operações tipadas com `HANDLER_CACHE`
para manter identidade no registry, links tipados e projeção `Surface`. Como o adaptador delega
`ETag`, `Cache-Control`, `Content-Type` e `Content-Length` ao handler nesse modo, o consumidor
reimplementou `document()` e `etag_matches()`: montava `200`/`304`/`HEAD`, `If-None-Match`, `*`
e os headers de representação. A lógica era mais estreita que a política do router e deixava um
adaptação de roteamento fora do contrato.

## Pedido

Servir um documento cuja identidade vem de um manifesto sem que cada consumidor reescreva
requisição condicional e montagem de resposta. Manter a distinção entre assets montados, que são
imutáveis, e documentos de handler, que são revalidados.

## População afetada

Consumidores que publicam HTML selado por hash com rota tipada, como portal, landing e páginas
estáticas com `link::<R>()` e `Surface`. Nenhuma pessoa usuária muda de autorização, CSRF ou
política de origem.

## Oráculo

**Derivado** das regras condicionais de RFC 9110 já implementadas em `policy.rs` e da invariante
de que `Asset` é identidade imutável. O oráculo não prova interoperabilidade com caches ou
proxies específicos.

## Contraexemplo

`home` e `page` comparam `If-None-Match` à mão, esquecem `If-Match`, `If-Modified-Since` e
`If-Unmodified-Since`, e divergem do validador derivado pelo adaptador quando a rota muda de
política. Outro contraexemplo é tratar `If-None-Match: *` como "seguir" para um recurso cuja
existência o handler já sabe.

## Alternativa real

Manter `document()` no consumidor e documentar que `HANDLER_CACHE` sempre delega a condicional.
Rejeitada: duplicação de política em cada app e risco de `304` inconsistente entre assets
montados e documentos selados.

## Escolha

- `Asset::document_response(&Method, &HeaderMap)` passa a ser o caminho sancionado para
  documentos selados em `HANDLER_CACHE`. Emite `ETag`, `Repr-Digest`, `Content-Type`,
  `Content-Length`, `Cache-Control: public, no-cache`, `Last-Modified` quando declarado e corpo
  vazio em `HEAD`.
- `policy::evaluate_conditional_asset` reusa os comparadores da política, mas marca a
  representação como existente. Por isso `If-None-Match: *` responde `304` em `GET`/`HEAD` e
  `412` em método inseguro; em `evaluate_conditional`, usado antes do caso de uso, `*` continua
  seguindo adiante porque a existência ainda é desconhecida.
- `serve_revalidated` do adaptador passa a chamar a mesma função `asset::revalidated_response`,
  com cache imutável. Assets montados e documentos de handler não têm duas implementações de
  `ETag`/`HEAD`/`304`.
- `HANDLER_CACHE` continua entregando a política de representação ao handler; o helper apenas
  fecha um caso repetido, sem remover a opção de devolver `Response` próprio.

## Consequência

- Nome público novo: `Asset::document_response`.
- `asset::revalidated_response`, `asset::etag_matches` e `policy::evaluate_conditional_asset`
  são `pub(crate)`: costura interna, não superfície.
- `Asset` guarda `last_modified_epoch` calculado no boot, sem parse de data por requisição.
- Testes: `document_response_covers_conditional_head_and_digest`,
  `home_keeps_identity_and_answers_304` e `etag_is_content_identity`.
- `fire-test` removeu `document()` e `etag_matches()`; `/` e páginas soltas chamam o helper.

## Não provado

Comportamento de caches HTTP reais diante de `Repr-Digest` em documento `304`, nem
interoperabilidade com clientes que enviam condicionais combinados de forma incomum. Nenhum
teste de navegador foi executado para esta mudança.

## Gatilho de reavaliação

Novo consumidor com política de cache diferente de `public, no-cache` para documento selado;
necessidade de `Range` em documento de handler; ou divergência entre `If-Match` de asset montado
e de documento selado.
