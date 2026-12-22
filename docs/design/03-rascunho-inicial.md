# router-auy — síntese das referências e rascunho inicial

> **Status: rascunho de desenho, não é contrato.** O crate existe; a versão da época era `0.1.0` e a árvore atual é `0.4.0`; o que segue é o rascunho histórico.
> Norma: `MODULE.md` e a tese em `../AIOA-thesis/`; em divergência, eles vencem.
> Este documento responde a três perguntas: o que cada roteador de referência decide,
> o que atravessa para o `router-auy` e qual é a menor superfície coerente para começar.
>
> Referências clonadas em `_ref/` (leitura apenas; nunca editar):
> `hono` (`aa9467b`), `axum` (`8fefe6e`), `matchit` (`4b5a2c3`), `express` (`43fca52`),
> `fastapi` (`fa94265`). Mapas detalhados: [`../ref/hono.md`](../ref/hono.md),
> [`../ref/axum-matchit.md`](../ref/axum-matchit.md), [`../ref/express.md`](../ref/express.md),
> [`../ref/fastapi.md`](../ref/fastapi.md).

## 1. O que cada referência ensina

| Referência | Mecanismo central | O que atravessa | O que não atravessa |
|---|---|---|---|
| **Hono** | Multimatch ordenado; `SmartRouter` escolhe `RegExpRouter` ou `TrieRouter` no primeiro match | Superfície encadeada, grupos por prefixo, `Context`, params tipados no compilador, cliente RPC | Roteador próprio, DSL `:id{regex}`, multimatch por ordem de registro, `HEAD` executando `GET`, params como `string` |
| **axum** | `matchit` para path + `MethodRouter` por verbo + `Route` por serviço | O matcher e o dispatcher; `TypedPath` com `PATH` e `to_uri`; `405` com `Allow`; `merge`/`nest` | `Path<String>`/`HashMap` no handler público; panic em conflito; `nest` com prefixo dinâmico; `HEAD` caindo no `GET` |
| **matchit** | Árvore radix de bytes; conflito estrutural recusado na inserção; estático vence; backtracking para wildcard | Semântica de match determinística e zero-copy no caso comum | Nomes de parâmetro normalizados podem surpreender; limite de 26 parâmetros é panic; `merge` pode ser parcial |
| **Express** | Pilha linear por ordem de registro; regexp por camada; `next()` | A forma `app.get(path, ...handlers)` e a inspeção do estado da requisição (`req.route`) | Ordem como autoridade, params mutáveis, dispatch por aridade, erro assíncrono engolido, `path-to-regexp` |
| **FastAPI** | Assinatura tipada como contrato; um registro alimenta matching, validação e OpenAPI | Um contrato único alimentando várias projeções; erros agregados e endereçáveis | Inferência de origem por anotação, grafo de injeção paralelo, override global, `redirect_slashes`, corpo ilimitado |

A lição comum: **o roteador é um registro de operações com uma projeção HTTP**. O que diferencia
os bons é quanto do contrato vive no tipo (Hono no compilador TS, FastAPI na assinatura, axum no
trait) e quanto vive em convenção de runtime (Express na ordem).

## 2. O que já manda neste projeto

Os invariantes de `MODULE.md` não são sugestões desta síntese. Em especial:

- `route.no_runtime_path_compiler` — `axum`, `matchit` e `PathParams::to_uri()` são a única verdade em runtime; `:id` vira `{id}` em macro, sem segundo roteador. Isso decide a
  pergunta "Hono ou axum?": **o matcher e o dispatch são herdados do axum/matchit**; do Hono vem
  apenas a forma da superfície.
- `route.typed.params` — nenhum handler público recebe `Path<String>`/`HashMap`.
- `route.link.typed` — todo link interno nasce de `RouteSpec`.
- `route.registry.closed` — operação fora do registro falha com `unmatched.operation` e opções.
- `route.conditional.before_use_case` — `HEAD`/`304` não executam o caso de uso.
- `route.validation.before_effect`, `route.headers.canonical`, `route.cookie.scoped`.

O Hono é norte de **ergonomia**, não de semântica de dispatch. Onde os dois conflitam, o
invariante vence e a ergonomia é preservada por outro meio (tipo, builder, extractor).

### 2.1 A maior divergência: precedência

Hono e Express vencem por **ordem de registro**; `matchit` vence por **especificidade**
(`docs/ref/axum-matchit.md` §3; `docs/ref/hono.md` §3). Adotar ordem seria, na prática, manter um
segundo roteador sobre o `matchit` para decidir quem ganha. Rejeitado: **precedência é a do
`matchit`**, documentada e testada. Middleware global continua possível por camadas explícitas,
não por "registrar antes".

### 2.2 A segunda divergência: `HEAD`

Hono executa o `GET` inteiro e descarta o corpo (`docs/ref/hono.md` §2.4). O axum faz o mesmo:
`get()` registra `HEAD` e o dispatch cai no `GET` (`docs/ref/axum-matchit.md` §2.5). Isso viola
`route.conditional.before_use_case`. A correção é registrar um endpoint `HEAD` explícito por
operação `GET`, que responde apenas com a política derivada.

## 3. Decisões propostas

Legenda ADR: **sim** = muda contrato público, modelo de dispatch ou abre costura; precisa de
`decisions/<id>.md` no mesmo diff. **não** = consequência direta dos invariantes atuais.

| # | Decisão | Recomendação | Evidência / razão | ADR |
|---|---|---|---|---|
| D1 | Matcher e dispatcher | Herdar `matchit` + `axum`; nenhum roteador próprio | `route.no_path_compiler`; `docs/ref/axum-matchit.md` §2 | não |
| D2 | Precedência | Especificidade do `matchit`, nunca ordem de registro | §2.1 acima | não |
| D3 | Registry | Fechado, declarado pelo consumidor, validado em `finish()`; sem registro dinâmico | `route.registry.closed`; Hono registra dinamicamente (`docs/ref/hono.md` §4) | não |
| D4 | Fonte do path | `R::Params::PATH` (de `TypedPath`), sem `const PATH` duplicado em `RouteSpec` | um campo duplicado é uma divergência futura; `TypedPath` já é a testemunha | não |
| D5 | Params | Struct `TypedPath` com campos newtype; validação de domínio no `Deserialize` do newtype; rejeição vira envelope | `route.typed.params`, `route.validation.before_effect`; `docs/ref/axum-matchit.md` §6 | sim (D5a: `serde` no newtype vs. segunda etapa explícita) |
| D6 | Link | `link::<R>(&params) -> Uri` = `params.to_uri()`; query opcional por tipo | o derive de `TypedPath` já gera `Display` percent-encoded (`_ref/axum/axum-macros/src/typed_path.rs:119-140`) — **não há segundo compilador** | não |
| D7 | Middleware | Camadas tipadas de política derivadas de `RouteSpec`; autorização nunca por ordem | `route.registry.closed`; `docs/ref/express.md` §3 | não |
| D8 | Ordem por requisição | match → 405 → decisão de auth → params → condicional → corpo/CSRF → caso de uso → política de resposta | ver §5; auth como extractor antes do corpo | sim (D8a: auth × 405) |
| D9 | `HEAD` | Endpoint `HEAD` explícito; responde só cabeçalhos de política | `route.conditional.before_use_case`; §2.2 | não |
| D10 | `304` | Validador **declarado** (`OperationId` + params + versão de representação), nunca hash do corpo | hash do corpo exigiria render; invariante proíbe | sim (D10a: origem do validador) |
| D11 | Erros de montagem | `finish() -> Result<Router, RouteError>`; conflito detectado com `matchit` antes do axum | axum faz panic (`docs/ref/axum-matchit.md` §2.5) | sim (D11a: política de erro de montagem) |
| D12 | 404/405 | Mapear para `unmatched.operation` com opções válidas na borda do registry | `route.registry.closed`; hoje cairia no 404 padrão | sim (D12a: mapeamento) |
| D13 | Grupos/nesting | `merge` de routers com paths absolutos; sem `nest` dinâmico; prefixo estático só com ADR | `Path` vaza capturas do pai em nesting (`docs/ref/axum-matchit.md` §6) | sim se `scope` existir |
| D14 | Trailing slash | Estrito: `/x` ≠ `/x/`; sem redirect implícito | axum já é estrito; redirect altera cache e `Location` | sim se houver redirect |
| D15 | Limite de corpo e CSRF | Declarados por operação no adaptador; default seguro e pequeno; CSRF por requisição antes de método não seguro | FastAPI não limita por padrão (`docs/ref/fastapi.md` §4) | sim para os defaults |
| D16 | Headers e cookies | Derivados no adaptador a partir de estrutura tipada; `__Host-`, `HttpOnly`, `Secure`, `SameSite`; valor nunca do request | `route.headers.canonical`, `route.cookie.scoped` | não |
| D17 | OpenAPI / cliente | Não nesta fase; o registry é a porta (`operations()`), a projeção vem depois | FastAPI mostra o ganho e o furo (`docs/ref/fastapi.md` §2.9) | sim quando entrar |

## 4. Rascunho inicial do contrato

Rascunho histórico: o contrato implementado e o estado de publicação estão em `MODULE.md`. O roteador passou a ter macros próprias (`route!`, `get_route!`) sobre `axum`; o esboço abaixo não descreve a API atual.

```rust
// contrato: sem I/O, sem regra de negócio, sem Response própria
pub trait RouteSpec: sealed::Sealed {
    const OP: OperationId;                    // enum fechado do consumidor
    const METHOD: Method;
    const AUTH: AuthRequirement;              // Public | Authenticated(Level); não autoriza
    type Params: TypedPath + DeserializeOwned; // newtypes, nunca String/HashMap
    type Body: DeserializeOwned;
    type Output: IntoResponse;
}

// path é derivado, não redeclarado
pub fn path<R: RouteSpec>() -> &'static str { R::Params::PATH }

// link = a mesma testemunha que o match; percent-encoding vem do derive
pub fn link<R: RouteSpec>(params: &R::Params) -> Uri { params.to_uri() }

// builder encadeado: a forma do Hono, com o registry fechado do AIOA
pub struct Routes<S = ()> { /* axum::Router<S> + Vec<RouteEntry> */ }

impl<S> Routes<S> {
    pub fn new() -> Self;

    /// Registra a operação. `H` só compila se o primeiro extractor for `R::Params`.
    pub fn mount<R, H, T>(self, handler: H) -> Self
    where
        R: RouteSpec,
        H: Handler<T, S>,
        T: SecondElementIs<R::Params>;

    /// União sem prefixo: os PATHs já são absolutos.
    pub fn merge(self, other: Routes<S>) -> Self;

    /// Política de resposta derivada; nunca autoridade de auth.
    pub fn policy<P: ResponsePolicySpec>(self) -> Self;

    /// Fecha o registry: valida OP/METHOD/PATH únicos e conflitos estruturais.
    pub fn finish(self) -> Result<axum::Router<S>, RouteError>;
}

pub enum AuthRequirement { Public, Authenticated(Level) }

pub struct ResponsePolicy {
    pub headers: HeaderSet,   // CSP, Referrer-Policy, X-Content-Type-Options, frame-ancestors
    pub cookie: CookiePolicy, // __Host-, HttpOnly, Secure, SameSite
    pub cache: CachePolicy,   // max-age, Vary fechado, validador declarado
}

pub enum Conditional { Proceed, NotModified { etag: ETag } }

pub enum RouteError {
    UnmatchedOperation { op: OperationId, valid: &'static [OperationId] },
    InvalidParams { op: OperationId, field: &'static str },
    DuplicateOperation { op: OperationId },
    RouteConflict { method: Method, path: String, with: OperationId },
    PolicyMismatch { op: OperationId },
}
```

Uso mínimo:

```rust
#[derive(TypedPath, Deserialize)]
#[typed_path("/orders/{id}")]
struct ShowOrder { id: OrderId }        // OrderId: Deserialize validando o domínio

impl RouteSpec for ShowOrder {
    const OP: OperationId = OperationId::ShowOrder;
    const METHOD: Method = Method::GET;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated(Level::User);
    type Params = Self;
    type Body = ();
    type Output = Json<Order>;
}

let app = Routes::new()
    .mount::<ShowOrder, _>(show_order)
    .mount::<ListOrders, _>(list_orders)
    .finish()?;
```

Três escolhas merecem destaque:

1. **`PATH` não é redeclarado.** `RouteSpec::Params: TypedPath` já carrega o path; duplicá-lo em
   `RouteSpec` criaria duas verdades que o compilador não compara.
2. **`link` não é um compilador.** O derive de `TypedPath` gera `Display` com percent-encoding de
   cada captura e `to_uri()` o consome. Qualquer interpolação manual de path seria o compilador
   disfarçado que `route.no_path_compiler` proíbe.
3. **`finish` é falível.** Conflito de rota é dado (operação, método, path, oponente), não panic.

## 5. Ordem de uma requisição

```mermaid
flowchart TD
    A[request] --> B[matchit: match do path]
    B -->|não casa| E404[unmatched.operation + opções]
    B -->|casa| C{método registrado?}
    C -->|não| E405[405 + Allow → unmatched.operation]
    C -->|sim| D[decisão de auth por requisição]
    D -->|nega| E401[401 estruturado]
    D -->|autoriza| F[Params: newtypes validados]
    F -->|inválido| E400[route.invalid_params]
    F --> G{HEAD ou If-None-Match satisfeito?}
    G -->|sim| H[304/HEAD: só política, sem caso de uso]
    G -->|não| I[limite de corpo, CSRF, corpo tipado]
    I --> J[caso de uso]
    J --> K[política de resposta: headers, cookies, cache]
```

Pontos que precisam de teste, não de suposição:

- `HEAD` e `304` **não** incrementam o contador do caso de uso.
- `405` acontece antes da auth; `401` antes de validar corpo (evidência: `route_layer` do axum
  autentica antes do 405 no fallback do `MethodRouter`, `docs/ref/axum-matchit.md` §2.5).
- params inválidos nunca chegam ao caso de uso; campos não declarados são descartados.
- headers canônicos e atributos de cookie são golden, com ordem estável.

## 6. Forma do módulo (mínima)

```text
router-auy/
├── MODULE.md
├── contract.rs      # RouteSpec, OperationId, AuthRequirement, ResponsePolicy, RouteError
├── mount.rs         # caso de uso: montar operação e fechar o registry
├── mount.test       # dispatch.unknown_operation_fails_loud, route_conflict_names_opponent
├── link.rs          # caso de uso: URI reversa a partir de TypedPath
├── link.test        # link.renamed_route_breaks_compile
├── policy.rs        # caso de uso: headers, cookies, cache, decisão condicional
├── policy.test      # headers.canonical_order, cache.conditional_skips_use_case
├── axum.rs          # mundo: adaptador axum, extractors, 404/405, HEAD explícito
└── axum.test        # boundary.input_before_use_case, cookie.scoped_by_root
```

Cinco arquivos respondem as oito perguntas: `MODULE.md`, `contract.rs`, `mount.rs`, `mount.test`,
`axum.rs`. `link.rs`/`policy.rs` existem porque são casos de uso com prova própria, não porque
"código de roteador mora em pasta".

## 7. ADRs a escrever antes da primeira linha

| ID | Gatilho | Alternativa real |
|---|---|---|
| `ADR-router-001` | Política de erro de montagem | `Result` com conflito nomeado vs. panic do axum |
| `ADR-router-002` | Fonte do path | `RouteSpec::PATH` vs. `Params::PATH` (recomendado) |
| `ADR-router-003` | Validação de params | `Deserialize` do newtype vs. segunda etapa explícita no adaptador |
| `ADR-router-004` | Auth × 405 | 405 antes da auth (recomendado) vs. 401 antes |
| `ADR-router-005` | Origem do validador `ETag` | versão declarada (recomendado, sem banco) vs. hash do corpo (proibido pelo invariante) |
| `ADR-router-006` | Mapeamento 404/405 | `unmatched.operation` vs. manter 404/405 cru |
| `ADR-router-007` | Prefixo/scope | `merge` absoluto (recomendado) vs. `scope` estático |
| `ADR-router-008` | Defaults de corpo/CSRF/cache | limites pequenos e `private` por padrão |

## 8. Riscos e limites honestos

1. **Validador de `304`.** Derivar `ETag` de `OperationId` + params + versão só é correto se o
   consumidor declarar a versão certa; isso precisa de golden e de um teste de invalidação.
2. **`TypedPath` não impede campo `String`.** O `trybuild` de `route.typed.params` precisa cobrir
   campo `String` e captura órfã, não só a assinatura do handler.
3. **Conflito normalizado.** `matchit` normaliza nomes de parâmetro: `/{a}/x` e `/{b}/x` conflitam.
   A validação de `finish` precisa reproduzir a semântica do matcher, não comparar strings.
4. **Custo por requisição.** O axum aloca `Vec` + `Arc<str>` por captura ao copiar para extensions.
   Nenhuma otimização própria se justifica antes de medir; qualquer corte deve preservar
   `matchit` como verdade.
5. **Ergonomia vs. registry fechado.** O Hono registra rotas em runtime e tipa por overloads; nós
   fechamos o conjunto. A ergonomia preservada é a leitura encadeada, não a mutabilidade.
6. **Nada aqui foi medido.** Não há benchmark deste projeto; números do upstream são citados como
   upstream, nunca como resultado nosso.

## 9. Próximo passo

Base vermelha primeiro: escrever `dispatch.unknown_operation_fails_loud` e `route_conflict_names_opponent`
antes de qualquer implementação; decidir `ADR-router-001`, `ADR-router-003` e `ADR-router-005` no
mesmo diff; só então criar o crate mínimo com `contract.rs` + `mount.rs` sobre `axum`.
