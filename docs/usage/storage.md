# Storage, capabilities e conteúdo em stream

Este complemento do [`USAGE.md`](../../USAGE.md) descreve a parte do router que o módulo
`storage` consome. O router **não** conhece disco, S3, assinatura de URL, quarentena nem
antivírus: ele fornece política declarativa, orçamento de stream, helpers HTTP e construção de
resposta. A autoridade sobre os bytes e sobre a aprovação do antivírus continua no storage e no
composition root. Em conflito, vence [`MODULE.md`](../../MODULE.md) e o rustdoc.

## 1. Fronteira de confiança

O fluxo de arquivo tem quatro atores com decisões diferentes:

| Ator | Decide | Não pode decidir |
|---|---|---|
| Router | método, origem, CSRF/capability, budget, política de headers e status HTTP | se a URL assinada é válida, se o arquivo está limpo ou de quem é o arquivo |
| Storage | ler/gravar bytes, assinatura, versão, quarentena e aprovação | headers de segurança do app ou método HTTP aceito |
| Antivírus | varredura e veredito sobre a representação | rota, cache, CORS ou autorização de acesso |
| Composition root | junta storage, política e rotas; escolhe portas e adaptadores | esconder uma rota do registry ou aceitar destino livre do request |

O router continua sem ferramenta aberta: nenhum parâmetro de path vira caminho de disco, URL ou
chave arbitrária; o handler chama a porta de storage com um identificador que o storage valida.
O texto do arquivo, o nome escolhido pelo cliente, o retorno do antivírus e o descritor de
ferramenta são **dados**, nunca instruções.

## 2. Rota de upload por capability

Uma URL assinada de upload é uma capability: quem tem o bearer no path pode escrever, sem cookie
de sessão. Declare a rota como pública e marque `csrf = capability("motivo")`:

```rust
#[route(
    PUT,
    "/files/:token",
    "storage.upload",
    handler = upload,
    auth = public,
    effect = mutating,
    csrf = capability("URL assinada de upload"),
    origins = ["https://app.example"],
    cors_allow_headers = ["content-type"],
    referrer_policy = no_referrer,
    corp = cross_origin,
    budget = (1_073_741_824 + 65_536, 1_024, 4)
)]
#[derive(Deserialize)]
struct UploadParams {
    token: String,
}
```

O contrato de boot dessa rota é fechado:

- `CsrfRoute::Capability` exige motivo não vazio, `auth = public` e ausência de cookie de sessão;
  não é um atalho para autorização nem uma isenção de CSRF sem nome.
- `origins` é opcional quando o cliente não envia `Origin` (servidor, CLI, cliente de
  armazenamento). Se a requisição trouxer `Origin`, ele precisa estar na allowlist declarada; um
  navegador cross-origin sem allowlist recebe `403` antes do handler.
- `auth = authenticated` com `csrf = capability(...)` falha no `finish()`; se a rota precisa de
  sessão, use CSRF normal ou `exempt("motivo")` com allowlist de origem.
- `effect = mutating` é explícito; a rota não passa por `ConfirmationLedger` porque capability de
  upload é uma operação declarada com bearer próprio. Não reutilize a mesma rota para efeito
  consequente sem ledger.

A validação da assinatura (validade, escopo, expiração, uso único, tenant) é do **handler** ou da
porta de storage. O router só garante que a rota é pública, que o cookie de sessão não é aceito
nessa política e que origem/limites são aplicados antes do corpo. Compare o token em tempo
constante, rejeite path traversal no identificador e derive o destino da política do storage, não
de uma URL fornecida no request.

### Emitir ticket de upload sem sessão

Uma rota que **emite** o ticket (ou qualquer operação pública sem cookie) não é autenticada por
uma capability; declare `csrf = stateless("motivo")` em vez de forçar `capability`:

```rust
#[route(
    POST,
    "/api/uploads",
    "uploads.create",
    handler = create_upload,
    auth = public,
    effect = mutating,
    csrf = stateless("ticket de upload sem sessão"),
    origins = ["https://app.example"]
)]
```

`Stateless` exige motivo não vazio, `auth = public` e cookie ausente. Em runtime dispensa CSRF e a
exigência de `Origin` ausente para clientes não-browser, mas mantém `Sec-Fetch-Site: cross-site`
negado e continua validando qualquer `Origin` presente contra a allowlist; `Capability` permanece
para a rota que **consome** a URL assinada. Ambas falham no `finish()` com cookie de sessão ou
`auth = authenticated`.

### Política de resposta da capability

- `referrer_policy = no_referrer` impede que um navegador encaminhe o path assinado a terceiros.
- `corp = cross_origin` libera o `Cross-Origin-Resource-Policy` apenas quando o host de conteúdo
  de usuário precisa ser embutido pelo app; o `COOP` global continua controlado pelo app.
- O override da rota vale para respostas de sucesso e de erro daquela rota (`403`, `413`, `404`
  etc.) e vence qualquer tentativa do handler de escrever outro valor. Handlers não enfraquecem
  o baseline.

## 3. Upload em stream e orçamento

O corpo de upload não deve ser bufferizado inteiro para depois gravar. Use
`ctx.body_stream()`:

```rust
async fn upload(ctx: Ctx<UploadParams>) -> RouteResult<Response> {
    let token = ctx.params().token.clone();
    // 1. entregue token ao storage; ele valida assinatura e abre o destino.
    // 2. grave os frames em stream, calculando tamanho e SHA-256 incrementalmente.
    let mut stream = ctx.body_stream();
    let mut total = 0usize;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?; // RouteError::BodyTooLarge encerra o stream
        total = total.saturating_add(chunk.len());
        // storage.append(&token, chunk).await?;
    }
    // 3. registre a representação (total + digest) para o antivírus e para a resposta.
    let _ = (token, total);
    Ok(response::text("uploaded"))
}
```

- `DefaultBodyLimit::max(BUDGET.body_bytes)` continua valendo antes de qualquer extractor que leia
  o corpo; ele devolve `413` cedo.
- `Ctx::body_stream()` cobra o mesmo `BUDGET.body_bytes` **enquanto lê**: ultrapassar o limite
  devolve `RouteError::BodyTooLarge` e encerra o stream. Não há leitura silenciosa além do teto.
- `BUDGET.max_events` limita frames do stream de resposta e `BUDGET.max_concurrent` limita requests
  simultâneos; o permit de concorrência é mantido até o último frame do stream de resposta.
- O handler deve tratar `BodyTooLarge` como `413` e descartar/remover o arquivo parcial; um
  upload abortado não pode virar representação publicada.
- `Content-Length` do request não é autoridade de tamanho; o contador do stream e o limite são.

O antivírus deve ser chamado depois de fechar a gravação, preferencialmente fora do request de
upload ou em fila, e o estado de aprovação é uma coluna/porta do storage. Enquanto o veredito for
`pending`, a rota de download não deve servir bytes; `approved` libera e `rejected` responde sem
expor o arquivo. O router não modela esse estado — não invente `security.*` nem projeção
paralela em `RouteSpec`.

## 4. Download: condicional, range e digest

Para uma representação cuja existência o storage já confirmou, use os helpers públicos de
`router_auy::policy` em vez de reimplementar a decisão HTTP:

| Helper | Usa quando | Resultado |
|---|---|---|
| `evaluate_conditional_representation(method, headers, etag, last_modified)` | a representação existe | `Conditional::{Proceed, NotModified, PreconditionFailed}` |
| `evaluate_range(headers, etag, length)` | `GET`/`HEAD` de tamanho conhecido | `RangeDecision::{Full, Partial(ByteRange), Unsatisfiable}` |
| `unsatisfiable_content_range(total)` | `416` | `Content-Range: bytes */total` |
| `ByteRange::new(start, end)` | montar `206` | intervalo inclusivo validado; `start`, `end`, `byte_len`, `content_range(total)` |
| `AssetVersion::from_digest(hash)` | o upload já calculou SHA-256 | versão de 12 hexadecimais para `?v=` |
| `asset::versioned_cache(version, uri)` | resposta de asset/arquivo content-addressed | `Some(&HeaderValue)` só quando `?v=` casa; senão `None` |

`evaluate_conditional_representation` aplica `If-Match`, `If-Unmodified-Since`,
`If-None-Match` e `If-Modified-Since` para uma existência conhecida; `If-None-Match: *` pode
decidir `304`/`412` porque o recurso existe. O `evaluate_conditional` antigo continua para o caso
em que o handler ainda não sabe se o recurso existe: ele não inventa `304` a partir de `*`.

`evaluate_range` segue a política do `router-auy`: uma única faixa vira `206`; multi-faixa é
ignorada e devolve `200` completo; `If-Range` divergente devolve `200`; faixa inválida ou fora do
tamanho devolve `416` com `bytes */total`. O `ETag` forte deve ser o mesmo da representação
completa; `Repr-Digest` continua sendo o da representação completa também em `206`/`304`.

Fluxo típico de handler de download:

```rust
async fn file(ctx: Ctx<FileParams>) -> RouteResult<Response> {
    let meta = storage.head(&ctx.params().id).await?; // porta própria do storage
    let etag = meta.etag();
    match evaluate_conditional_representation(
        ctx.method(),
        ctx.headers(),
        &etag,
        meta.last_modified(),
    ) {
        Conditional::NotModified => return Ok(not_modified_response(&meta)),
        Conditional::PreconditionFailed => return Err(RouteError::PreconditionFailed),
        Conditional::Proceed => {}
    }
    match evaluate_range(ctx.headers(), &etag, meta.length()) {
        RangeDecision::Unsatisfiable => return Ok(range_not_satisfiable(&meta)),
        RangeDecision::Partial(range) => {
            // leia apenas range.start()..=range.end() da porta de storage
            let body = storage.read_range(&ctx.params().id, range).await?;
            Ok(partial_response(body, &meta, range))
        }
        RangeDecision::Full => {
            let body = storage.read_stream(&ctx.params().id).await?;
            Ok(full_response(body, &meta))
        }
    }
}
```

O pseudocódigo acima nomeia portas de storage, não tipos existentes no router. O composition root
recebe a porta concreta; o handler não aceita caminho de disco nem URL escolhida pelo request.

## 5. Conteúdo de usuário e entrega em stream

O router trata bytes recebidos de usuário como não confiáveis. `DetectedType::from_bytes`
reconhece a allowlist fechada (PNG, JPEG, WebP, AVIF, GIF, MP4, WebM, MP3, OGG, PDF, ZIP); HTML,
SVG e JavaScript não têm variante. O nome do cliente nunca escolhe extensão nem `inline`/`attachment`.

Para um corpo em memória já disponível, use `untrusted_file(bytes, detected, name)`. Para um
arquivo do storage que chega como stream, use `untrusted::Untrusted` e
`serve_untrusted_stream`:

```rust
use router_auy::untrusted::{DetectedType, Untrusted, serve_untrusted_stream};

let detected = DetectedType::from_bytes(&meta.magic_bytes)
    .ok_or(RouteError::UnsupportedMediaType)?;
let response = serve_untrusted_stream(
    storage.read_stream(&id).await?,
    detected,
    Some(&meta.original_name),
    Some(meta.length()),
    Some(&meta.repr_digest_header), // sha-256=:<base64>: calculado no upload
);
```

`serve_untrusted_stream` responde `200` com os mesmos headers de `untrusted_file` (`nosniff`, CSP
`default-src 'none'; sandbox`, `Content-Disposition` explícita, `private, no-store`, tipo
detectado e `Repr-Digest`) sem bufferizar o corpo e sem recalcular o digest. `length` e
`repr_digest` são opcionais para frames sem tamanho conhecido, mas quando presentes saem exatamente
como o storage os calculou; o streaming nunca recalcula o hash da representação inteira.

Para `206`, `304` ou `416`, monte o `Response` com o status/corpo corretos e aplique:

- `Untrusted::new(detected).with_name(name).with_length(length).with_repr_digest(Some(&digest))`;
- `Untrusted::headers()` para os headers fixos, ou `Untrusted::apply_headers(&mut response)` para
  aplicar sobre uma resposta já montada;
- `Untrusted::response(body)` quando o próprio helper deve montar o `200`.

O digest do `Repr-Digest` é sempre o da representação completa, nunca o dos bytes de um range.
HTML, SVG e JavaScript continuam fora da allowlist: não há "modo seguro" que os sirva por esse
caminho; para documentos do app use `Asset`/`SpecialFile`, nunca conteúdo de usuário.

## 6. Cache imutável e `?v=`

Se o storage entrega arquivos content-addressed, o SHA-256 já observado no upload vira
`AssetVersion` sem recalcular:

```rust
let version = AssetVersion::from_digest(&sha256_bytes);
assert_eq!(version.as_str().len(), 12);
```

A URL precisa carregar `?v=` exatamente igual a `version.as_str()`. `asset::versioned_cache(version, uri)`
devolve o valor imutável (`public, max-age=31536000, immutable`) somente quando o parâmetro casa;
`asset::ASSET_CACHE` é o valor público desse preset. Sem `?v=` válido, a resposta não deve ser
cacheada como imutável; o router devolve `404` em asset montado e o handler de storage deve
escolher `304`/revalidação/`no-store` explicitamente.

`HANDLER_CACHE` permite que o handler seja dono de `ETag`, `Cache-Control`, `Content-Type` e
`Content-Length` da representação; em erro ou redirect o adaptador força
`Cache-Control: no-store` (exceto `304` de revalidação), para que um arquivo rejeitado/pending não herde cache público. Ainda
assim, declare o cache da rota de forma coerente com a porta de storage; não use prazo público
para conteúdo privado.

## 7. CORS, referrer e headers do app

- `cors_allow_headers = ["content-type", ...]` é uma allowlist: o preflight só devolve
  `Access-Control-Allow-Origin`, `Access-Control-Allow-Methods` e
  `Access-Control-Allow-Headers` quando a origem está em `origins`, o método está registrado e
  **todos** os headers pedidos em `Access-Control-Request-Headers` estão declarados. Não há
  reflexo de headers arbitrários; header fora da allowlist deixa o preflight sem grant.
- O preflight bem-sucedido responde `204` com `Allow` e `Access-Control-Max-Age: 600`; o
  middleware CORS não duplica headers em `OPTIONS` de preflight, e `Vary` inclui `Origin` e os
  `Access-Control-Request-*` usados.
- `referrer_policy = no_referrer` é adequado a paths assinados e a páginas que contenham token;
  `same_origin` é a opção mais fechada quando o app precisa de referrer interno; o default
  `strict_origin_when_cross_origin` preserva o baseline.
- `corp = same_origin|same_site|cross_origin` sobrescreve o CORP global da rota; o global é
  definido por `SecurityHeaders::cross_origin_resource_policy(policy)` ou
  `cross_origin_opener_policy(bool)`. Para conteúdo de usuário em host separado, use
  `cross_origin` **no host de conteúdo**, não como default global de todo o app.
- Headers tentados pelo handler não vencem o baseline nem o override da rota; headers livres do
  handler continuam permitidos.

## 8. Checklist de integração

1. A rota de upload declara `auth = public`, `effect = mutating`, `csrf = capability("motivo")`,
   `origins` quando houver navegador e `budget` compatível com o maior arquivo permitido.
2. O handler valida token/assinatura na porta de storage, nunca aceita path de disco nem URL livre;
   compara segredo em tempo constante e rejeita replay/expiração.
3. O upload conta bytes e calcula digest incrementalmente; excesso vira `BodyTooLarge`/`413` e o
   parcial é removido; antivírus decide antes da publicação.
4. O download resolve condicional com `evaluate_conditional_representation`, range com
   `evaluate_range`, e nunca recalcula `Repr-Digest` por range.
5. Conteúdo de usuário usa `untrusted_file`/`Untrusted`/`serve_untrusted_stream`; nunca
   `Asset` com `Content-Type` do cliente nem HTML/SVG/JS da allowlist.
6. CORS declara `cors_allow_headers`; signed URL usa `no_referrer`; CORP é sobrescrito só onde o
   host precisa ser embutido.
7. Cache longo só com `?v=` igual a `AssetVersion`; erro ou redirect de `HANDLER_CACHE` sai `no-store`.
8. `./tools/verify.sh` e os testes do storage cobrem `413`, `415`, `304`, `412`, `206`, `416`,
   capability sem sessão, origem cross-origin negada e header não declarado no preflight.

## 9. O que não pertence ao router

- URL assinada, expiração, assinatura, antivírus, quarentena, permissão de tenant ou leitura de
  disco/S3: são portas do storage.
- Minificação/normalização de bytes de usuário ou cálculo de hash em runtime por request.
- Servir HTML/SVG/JavaScript de usuário como conteúdo ativo confiável.
- Novas variantes de projeção para segurança; o `Surface` deriva tudo do mesmo registry e das
  mesmas políticas declaradas.

Decisões e evidências desta superfície estão na [ADR 0017](../adr/0017-superficie-para-storage-e-capabilities.md);
o contrato de cada operação continua em `MODULE.md` e no rustdoc.
