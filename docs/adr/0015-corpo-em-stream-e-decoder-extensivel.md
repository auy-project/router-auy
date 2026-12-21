# 0015 — Corpo em stream e decoder extensível

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

A área administrativa descrita em `maxima/public-v7` envia `multipart/form-data` com arquivos, usa formulários com upload e precisa transmitir o arquivo sem carregá-lo inteiro em memória. A superfície `0.2.0` decodificava só `application/json` e `application/x-www-form-urlencoded`; o único acesso ao corpo cru era `Ctx::bytes`, que bufferiza. Usar `mount_raw` com o extractor `Multipart` do axum funcionaria, mas abriria uma segunda superfície de declaração e furaria o contrato.

## Invariante

O adaptador continua decodificando corpo e query uma vez, antes do handler, sob o orçamento da operação. A decodificação padrão permanece JSON/urlencoded. Quando uma operação declara `body_decoder`, apenas aquela operação troca de decoder; nenhuma outra rota muda.

`Ctx::body_stream()` devolve os frames do corpo sem bufferizar a representação inteira. O limite de bytes vem de `RouteSpec::BUDGET`, e o orçamento de eventos/concorrência envolve o stream até o último frame.

O limite efetivo de qualquer decoder, inclusive `multipart`, é `BUDGET.body_bytes` (default 1 MB). `decode_declared` aplica `DefaultBodyLimit::max(limit)` nas `Parts` antes da extração: o default de 2 MB do axum nunca decide o teto de uma rota `router-auy`. Acima do limite a resposta é `413`.

## Escolha

- `RouteSpec::BODY_DECODER` é uma constante opcional, do tipo `BodyDecoder<Self::Body>`: um ponteiro de função que recebe `Parts`, `RequestBody` e `limit`, e devolve `BodyFuture<T>`. O default é `None`, então implementações manuais e rotas geradas antes desta decisão não mudam.
- `RequestBody` é um `http_body::Body` caixa com erro `RouteError`. O núcleo continua sem conhecer `axum`; o adaptador converte o corpo do framework para esse tipo.
- `#[route(..., body = T, body_decoder = path)]` emite a constante. A macro rejeita `body_decoder` sem `body = TYPE`.
- A feature opcional `multipart` fornece `router_auy::multipart::decode::<T>` e a trait `FromMultipart`. O implementador recebe o `Multipart` do axum e escolhe entre `field.text()` e encaminhar `field.chunk()` direto ao storage. `TextFields` cobre formulários somente de texto.
- `Ctx::body_stream()` devolve `axum::body::BodyDataStream`; nenhuma dependência de runtime foi acrescentada ao contrato e nenhuma superfície existente foi renomeada.
- `decode_declared` injeta `DefaultBodyLimit::max(limit)` nas `Parts` e reconstrói os extractores padrão com `Request::from_parts`, preservando extensões; JSON/urlencoded, `Ctx::bytes()` e `multipart` passam a obedecer ao mesmo `BUDGET`. `router_auy::multipart::field_error` reconhece `LengthLimitError` na cadeia de erro do axum/multer, devolvendo `413` mesmo com `Limited` em camadas.

## Consequência

- Invariantes `route.body.decoder` e `route.body.stream` registrados em `MODULE.md`, com testes nomeados `body_stream_yields_frames`, `body_decoder_is_used`, `multipart_decoder_respects_route_budget_over_axum_default` e `multipart_decoder_rejects_body_over_route_budget`.
- `USAGE.md` documenta a feature, o decoder e o stream; `CHANGELOG.md`, `README.md`, `SKILL.md`, `llms.txt` e `llms-full.txt` refletem a mesma superfície.
- Testes com `cargo test --all-features --locked` cobrem stream, decoder customizado e multipart; `fire-test` compila e passa com `router-auy/multipart` habilitado.
- `mount_raw` continua `doc(hidden)` e não é caminho de upload.

## Oráculo

**Derivado** da separação entre contrato e adaptador: uma operação já declara corpo e orçamento; trocar o módulo de decodificação por uma função é extensão local, não nova linguagem de rotas. O stream é a forma mínima de expor o corpo sem impor buffer ao consumidor.

## Contraexemplo

`body_decoder` em uma rota alterar a decodificação de outra: a constante pertence à `RouteSpec` da operação. `Ctx::body_stream()` exigir `mount_raw`: a API pública do `Ctx` já entrega o stream. Decodificar multipart no núcleo por default: isso adicionaria `multer` a toda aplicação, inclusive à que só serve JSON.

## Alternativa real

Adicionar um novo tipo de corpo ao `RouteSpec` com associated type para multipart. Rejeitada: associated type novo é quebra para todo implementador manual e exigiria mexer em todas as macros. A constante opcional com default `None` resolve o mesmo caso sem tocar nas rotas existentes.

## Não provado

Upload real de 1 GB, velocidade em rede, limites de discos remotos e integração com um storage específico. Os testes usam 2,5 MB (dentro de `budget` de 3,2 MB) e 3,3 MB (acima dele); o contrato entrega o stream e o limite, e o consumidor decide onde gravar.

## Gatilho de reavaliação

Necessidade de vários decodificadores por rota, codecs que exijam estado global, ou evidência de que `Parts::clone` no caminho do decoder é custo relevante em uploads pequenos.
