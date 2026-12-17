# HonoJS (`_ref/hono`, v5.0.3)

> Clone raso do HonoJS em `_ref/hono` (`_ref/hono/package.json:3`). É o norte de ergonomia do dono:
> `app.get('/users/:id', (c) => ...)` simples de ler, com tipagem inferida e um roteador plugável.

## 1. Modelo mental

Hono é uma fachada de registro sobre um `Router` plugável e um pipeline de handlers.
Cada chamada `app.get(path, ...handlers)` empilha entradas `[handler, metadados da rota]` no roteador.
O roteador não devolve "a rota": devolve **todos** os handlers que casam com método e path, em ordem de registro.
Isso une middleware e handler final numa única cadeia plana, sem uma pilha de middleware separada.
A requisição vira um `Context` compartilhado por toda a cadeia; `c.req.param()` lê o resultado do match.
A composição é estilo Koa (`next()` explícito): quem responde sem chamar `next()` encerra a cadeia.
O retorno do handler é um `Response` nativo (ou `void`); `c.json()` apenas constrói esse `Response`.
Parâmetros são strings decodificadas sob demanda; a tipagem é inteiramente em tempo de compilação TypeScript.
O roteador concreto é escolhido na primeira requisição (`SmartRouter`), não no registro.
Entrada e saída são `Request`/`Response` da Web API: nenhum objeto próprio de request/response.

## 2. Mecânica central

### 2.1 Registro de rotas

`HonoBase` gera os métodos de verbo no construtor (`_ref/hono/src/hono-base.ts:135-150`):

```ts
const allMethods = [...METHODS, METHOD_NAME_ALL_LOWERCASE] // get..query, all
allMethods.forEach((method) => {
  this[method] = (args1, ...args) => {
    if (typeof args1 === 'string') this.#path = args1
    else this.#addRoute(methodName, this.#path, args1)
    args.forEach((handler) => this.#addRoute(methodName, this.#path, handler))
    return this
  }
})
```

Consequências diretas:

- `#path` é **estado mutável da instância**. `app.get('/a', h); app.get(h2)` registra `h2` em `/a`.
  É o que permite `app.use('/api/*', auth)` seguido de rotas relativas, mas também é um pé de página.
- Cada handler vira uma entrada separada: `app.get('/x', mw, handler)` registra duas entradas em `/x`.
- `app.use(...)` registra com `METHOD_NAME_ALL` (`_ref/hono/src/hono-base.ts:166-177`); `app.all` idem.
- `#addRoute` faz `path = mergePath(this._basePath, path)`, monta `RouterRoute {basePath, path, method, handler}`,
  chama `router.add(method, path, [handler, r])` e guarda `r` em `routes` (`_ref/hono/src/hono-base.ts:316-333`).
- `app.route(prefix, subApp)` clona com `basePath(prefix)` e **re-registra** as rotas do sub-app no mesmo roteador,
  embrulhando o `errorHandler` do sub-app quando ele difere do padrão (`_ref/hono/src/hono-base.ts:217-250`).
- `#clone()` passa `router: this.router` adiante (`_ref/hono/src/hono-base.ts:184-191`): grupo e app raiz compartilham o roteador.

`METHODS` inclui o verbo não padrão `query` (`_ref/hono/src/router.ts:17`), usado em Hono 5.

### 2.2 Os cinco roteadores

Todos implementam `Router<T>` (`_ref/hono/src/router.ts:29-52`): `add(method, path, handler)` e
`match(method, path) -> Result<T>`, onde `Result` é `[[T, ParamIndexMap][], ParamStash] | [[T, Params][]]`
(`_ref/hono/src/router.ts:98`). Dois formatos de parâmetros: índice + array de capturas (RegExpRouter)
ou objeto pronto (demais).

| Roteador | Estrutura | `add` | `match` | Papel |
|---|---|---|---|---|
| `RegExpRouter` | trie por método + uma `RegExp` compilada + mapa estático | caro (tokeniza, valida ambiguidade, insere no trie) | muito barato (hit no mapa estático ou 1 `exec`) | padrão do preset completo |
| `TrieRouter` | trie por segmento com nós de padrão | barato | caminhada por segmento, pode ramificar (BFS) | fallback do `SmartRouter` |
| `SmartRouter` | lista de roteadores, decide no primeiro `match` | só acumula `[method,path,handler]` | custo do primeiro match inclui replay de tudo | escolhe o primeiro que aceitar |
| `LinearRouter` | array de rotas | barato | varredura linear com parser manual | preset `quick` |
| `PatternRouter` | array de `RegExp` por rota | compila regex por rota | varredura linear com `exec` | preset `tiny` |

O app padrão usa `SmartRouter({ routers: [RegExpRouter, TrieRouter] })` (`_ref/hono/src/hono.ts:26-33`).
Os presets trocam a composição: `quick` = `SmartRouter([LinearRouter, TrieRouter])`
(`_ref/hono/src/preset/quick.ts:19-25`) e `tiny` = `PatternRouter` puro (`_ref/hono/src/preset/tiny.ts:17-21`).

### 2.3 RegExpRouter em detalhe

**Registro** (`_ref/hono/src/router/reg-exp-router/router.ts:59-90`):

- Mantém `#handlers: method -> [handler, path][]` e `#tries: method -> Trie`.
- Ao ver um método novo, copia os handlers de `ALL` e reinsere os paths de `ALL` no trie do método
  (`_ref/hono/src/router/reg-exp-router/router.ts:69-75`). Assim middleware global e rotas específicas
  compartilham a mesma ordem de registro.
- Expande parâmetro opcional `:x?` em múltiplos paths antes de inserir (`_ref/hono/src/router/utils.ts:9-48`).
- `/*` é normalizado para `*` (`_ref/hono/src/router/reg-exp-router/router.ts:77-79`).
- Caminhos ambíguos lançam `UnsupportedPathError`; no `SmartRouter` isso faz cair para o próximo roteador.

**Trie e compilação** (`_ref/hono/src/router/reg-exp-router/trie.ts`, `node.ts`):

- Path estático é inserido caractere a caractere (`_ref/hono/src/router/reg-exp-router/trie.ts:16-21`).
- Path dinâmico é tokenizado em `:label{regex}`, `/*` ou caractere (`_ref/hono/src/router/reg-exp-router/trie.ts:41-57`).
- Cada token vira uma chave de filho: literal, `[^/]+` para `:label`, a regex do usuário, ou wildcard
  `[^]*` / `[^/]*` / `(?:|/[^]*)` (`_ref/hono/src/router/reg-exp-router/node.ts:55-150`).
- A inserção **rejeita ambiguidade**: regex que casa vazio, grupos de captura, `^` inicial, pattern de um
  caractere que colide com literal (`_ref/hono/src/router/reg-exp-router/node.ts:80-102`; `PATH_ERROR` em `:152`).
- Filhos são ordenados por `compareKey`: literal < pattern especial < `[^/]+` < wildcard
  (`_ref/hono/src/router/reg-exp-router/node.ts:24-47`), o que define a precedência da alternância.
- `buildRegExpStr` gera `(?:a|b)` para irmãos, `(k)@varIndex` para nó de parâmetro e `#index` para terminal
  de handler (`_ref/hono/src/router/reg-exp-router/node.ts:157-188`).
- `Trie.buildRegExp` troca `#n` por `$()` (grupo vazio marcador) e `@n` por nada, produzindo
  `[RegExp, indexReplacementMap, paramReplacementMap]` (`_ref/hono/src/router/reg-exp-router/trie.ts:61-85`).

**Match** (`_ref/hono/src/router/reg-exp-router/matcher.ts:10-33`):

1. `buildAllMatchers()` na primeira chamada; depois `this.match` é substituído pela versão compilada
   (`_ref/hono/src/router/reg-exp-router/matcher.ts:12,31`) e as estruturas de registro são liberadas
   (`_ref/hono/src/router/reg-exp-router/router.ts:101-103`).
2. Lookup exato no `staticMap[path]`; se houver, retorna sem regex.
3. Senão, um único `path.match(matcher[0])`.
4. `match.indexOf('', 1)` acha o grupo vazio que identifica a lista de handlers vencedora.

O `#buildMatcher` também resolve sobreposição de wildcard: para cada path, concatena os handlers de
wildcards cujo prefixo cobre o path (`covers`, `_ref/hono/src/router/reg-exp-router/router.ts:25-38,125-135`),
ordena por índice de registro e achata cada lista em `[handler, ParamIndexMap]`
(`_ref/hono/src/router/reg-exp-router/router.ts:116-141`).

### 2.4 Dispatch

`#dispatch` (`_ref/hono/src/hono-base.ts:341-405`):

1. `HEAD` delega para `GET` e devolve `new Response(null, resposta)` (`:348-351`). O handler de GET
   **executa inteiro** (banco incluso) e só o corpo é descartado.
2. Extrai o path da URL (`getPath`, `_ref/hono/src/utils/url.ts:111-152`): varredura de caracteres,
   sem `new URL()`; só entra no caminho caro se houver `%`.
3. `this.router.match(method, path)` → `matchResult`.
4. Cria o `Context` com request, path, matchResult, env, executionCtx, `notFoundHandler`, `errorHandler`
   (`_ref/hono/src/hono-base.ts:352-364`).
5. **Atalho de um handler**: se `matchResult[0].length === 1`, chama direto sem `compose`
   (`_ref/hono/src/hono-base.ts:366-385`). É o caso comum de uma rota só.
6. Senão, `compose(matchResult[0], errorHandler, notFoundHandler)` e exige `context.finalized` ao final
   (`_ref/hono/src/hono-base.ts:386-401`).

Fallback e erro:

- `notFound` padrão responde `404 Not Found` (`_ref/hono/src/hono-base.ts:31-33`); `app.notFound()` troca (`:311-314`).
- O error handler padrão reconhece `HTTPException` pelo método `getResponse()` (`_ref/hono/src/hono-base.ts:35-42`),
  senão loga e responde 500. `app.onError()` troca (`:291-294`).
- `HTTPException(status, {res, message, cause})` vive em `_ref/hono/src/http-exception.ts:42-78`.

### 2.5 Middleware e composição

`compose` (`_ref/hono/src/compose.ts:18-80`) mantém um único `index` e impede `next()` duas vezes.
Pontos finos:

- `context.req.routeIndex = i` antes de cada handler (`_ref/hono/src/compose.ts:45-48`), restaurado no
  `finally` do `next()` (`:55-56`). É o que faz cada handler enxergar **os próprios** parâmetros.
- Erros são capturados por handler e passados ao `onError`; `res` de erro sobrescreve mesmo já finalizado
  (`_ref/hono/src/compose.ts:58-76`).
- Fim da cadeia sem resposta: chama `onNotFound` se ainda não finalizado (`_ref/hono/src/compose.ts:68-72`).
- Middleware é só um handler com `next`; não há tipo separado em runtime, só no tipo (`MiddlewareHandler`
  em `_ref/hono/src/types.ts:88-93`).

### 2.6 Contexto e parâmetros

`Context` (`_ref/hono/src/context.ts`) guarda `#var` (Map), `#res`, `finalized` (`:369`), `#preparedHeaders`
e o `#matchResult`. `c.req` é criado sob demanda (`_ref/hono/src/context.ts:419-421`).

`HonoRequest.param` (`_ref/hono/src/request.ts:94-127`):

```ts
const paramKey = this.#matchResult[0][this.routeIndex]?.[1][key]
const param = this.#getParamValue(paramKey)
return param && tryDecodeURIComponent(param)
```

`#getParamValue` decide entre stash (RegExpRouter) e objeto direto (`_ref/hono/src/request.ts:126-128`).
A decodificação percent-encoded é preguiçosa e não pode falhar a requisição.

Respostas: `c.body`, `c.text`, `c.json`, `c.html`, `c.redirect` são getters que devolvem funções
(`_ref/hono/src/context.ts:749,769,797,818,847`). `c.json()` devolve `Response` com um tipo fantasma
`TypedResponse<T, U, 'json'>` que a inferência do RPC consome.

### 2.7 Tipagem de rotas e RPC

- `HandlerInterface` é um bloco de overloads (path + handler, handler + middleware + handler, etc.)
  que infere `P extends string` do literal do path e acumula `S & ToSchema<M, P, I, ...>`
  (`_ref/hono/src/types.ts:127-175`).
- `ToSchema` monta `{ [path]: { $get: { input, output, outputFormat, status } } }`
  (`_ref/hono/src/types.ts:2500-2530`); `Schema` é esse mapa agregado (`:2531`).
- `c.req.param()` infere as chaves a partir dos segmentos `:name` do path literal
  (`ParamKeys`, `_ref/hono/src/types.ts:2710`).
- O cliente RPC `hc<T extends Hono<any, any, any>>(baseUrl)` é um `Proxy`
  (`_ref/hono/src/client/client.ts:15-31,151`) que transforma acesso de propriedade em segmentos de path e a
  chamada em `fetch` tipado por `Client<T, Prefix>`: params, query, corpo e resposta vêm do `Schema`.
- `validator(target, fn)` é middleware: lê o alvo, roda a função e grava o resultado no request
  (`c.req.valid('json')`). Tipos do alvo são inferidos do último parâmetro do handler
  (`_ref/hono/src/validator/validator.ts:128-184`).

### 2.8 Desempenho

Por que o `RegExpRouter` é rápido no match:

- Uma única `RegExp` por método, executada uma vez por requisição, em vez de uma varredura por rota.
- Caminhos estáticos acertam um dicionário antes de qualquer regex (`_ref/hono/src/router/reg-exp-router/matcher.ts:17-20`).
- A seleção da lista de handlers é o índice de um grupo vazio já capturado, não uma busca.
- Parâmetros ficam num array de capturas; o objeto `{id: ...}` só é montado se `c.req.param()` for chamado.

O custo foi movido para o **registro e a primeira requisição**: tokenização, validação de ambiguidade,
compilação da regex e liberação das estruturas (`_ref/hono/src/router/reg-exp-router/router.ts:94-104`).
`PreparedRegExpRouter` pré-compila em build e aceita serialização (`buildInitParams`/`serializeInitParams`,
`_ref/hono/src/router/reg-exp-router/prepared-router.ts:127-166`) para eliminar o warmup em produção.

O repositório mede isso com `mitata` contra Express, find-my-way, koa-router, medley, memoirist,
radix3, rou3 e trek (`_ref/hono/benchmarks/routers/src/bench.mts`), e separa "registro + primeiro match"
em `_ref/hono/benchmarks/routers/src/bench-includes-init.mts`. Não reproduzi os benchmarks nesta análise:
não afirmo números.

## 3. Decisões do framework e trade-offs

| Decisão | Alternativa descartada | Ganho | Custo / evidência |
|---|---|---|---|
| Multimatch ordenado: todos os handlers que casam rodam em ordem de registro | first-match-wins por especificidade | middleware por path e handler coexistem sem pilha separada; `use('*')` global funciona | precedência é ordem de código, não especificidade; `/users/:id` antes de `/users/me` pode engolir `me` (`_ref/hono/src/router/common.case.test.ts:316-334`) |
| Uma `RegExp` por método, compilada no primeiro match | varredura por rota ou trie pura | match O(1) amortizado em JS, mapa estático grátis | registro caro, warmup na primeira requisição, classe de paths rejeitada (`_ref/hono/src/router/reg-exp-router/router.ts:94-104`; `node.ts:80-102`) |
| `SmartRouter` escolhe roteador no primeiro match, por replay | escolher no registro ou um roteador fixo | configuração zero: velocidade quando possível, correção quando não | primeiro request paga o replay; estado "já construído" torna `add` tardio impossível (`_ref/hono/src/router/smart-router/router.ts:21-61`) |
| `#path` mutável na instância do app | API só com path explícito | `app.get(h)`, `use('/api/*', mw)` e encadeamento fluido | registro depende de chamadas anteriores; difícil de analisar estaticamente (`_ref/hono/src/hono-base.ts:135-150`) |
| Parâmetros são `string`, tipados só no compilador | parse/validação em runtime por padrão | zero alocação no caminho comum; `param()` é opcional | `:id` é `string` em runtime; sem validação de faixa, formato ou newtype (`_ref/hono/src/request.ts:94-127`) |
| `next()` explícito + `Context` compartilhado (Koa) | composição implícita ou extractors que consomem o request | middleware pode ler e reescrever estado antes/depois; `routeIndex` isola params por handler | ordem importa silenciosamente; request pode ser consumido por um handler e faltar para o próximo (`_ref/hono/src/compose.ts:18-80`) |
| `Request`/`Response` nativos | objetos `req`/`res` próprios (Express) | portável entre runtimes e testável com `app.request()` | sem helpers nativos de resposta; Hono reconstrói `c.text`/`c.json` |
| Tipagem por overloads e `Schema` acumulado | validação runtime ou geração de código | inferência completa de path, params e resposta sem schema runtime | `types.ts` tem 2782 linhas de overloads; erros de tipo são difíceis; nada é verificado em runtime |
| `HEAD` = `GET` com corpo removido | rota HEAD própria ou curto-circuito | uma implementação só | executa efeitos colaterais do GET; conflita com `route.conditional.before_use_case` (`_ref/hono/src/hono-base.ts:348-351`) |
| `route()`/`basePath()` reusam o mesmo roteador | sub-roteador isolado | grupo é só prefixo, sem custo extra de match | estado compartilhado entre apps clonados (`_ref/hono/src/hono-base.ts:184-191,217-250`) |

## 4. Adotar / rejeitar para o router-auy

Norte: Hono para ergonomia; contrato atual em `MODULE.md` e `README.md` manda no resto.
"ADR" = a ideia exige decisão registrada porque muda um invariante ou o modelo de dispatch.

| Ideia Hono | Classe | Evidência | Por quê |
|---|---|---|---|
| Cadeia ordenada e explícita de handlers (`next()`), com prefixo de path | **ADR** | `_ref/hono/src/compose.ts:18-80` | nosso dispatch hoje é `axum` match-one + camadas; a cadeia plana muda o modelo. Pode ser expressa por nest/layers sem segundo roteador |
| Middleware por path (`use('/api/*', mw)`) | **Adotar** | `_ref/hono/src/hono-base.ts:166-177` | melhor ergonomia para auth/trace/log; em axum vira `nest` + `route_layer` |
| Multimatch em ordem de registro como precedência | **ADR** | `_ref/hono/src/router/common.case.test.ts:316-334` | queremos middlewares globais rodando antes, mas precedência por ordem de código é frágil; decidir entre ordem de registro e especificidade |
| Registro dinâmico aberto | **Rejeitar** | `_ref/hono/src/hono-base.ts:135-150` | viola `route.registry.closed`; o registry fechado é a razão do erro `unmatched.operation` |
| Parâmetro como `string` | **Rejeitar** | `_ref/hono/src/request.ts:94-127` | viola `route.typed.params`; capturas devem ser newtypes validados |
| DSL `:id` / `:id{regex}` e roteador próprio (RegExp/Trie) | **Rejeitar** | `_ref/hono/src/router/reg-exp-router/node.ts:55-150` | viola `route.no_path_compiler`; `axum`/`matchit`/`TypedPath` são a única verdade |
| Regex do usuário no path | **Rejeitar** | `_ref/hono/src/router/reg-exp-router/node.ts:80-102` | ambiguidade e risco de ReDoS; `matchit` já rejeita conflito |
| `HEAD` executando `GET` | **Rejeitar** | `_ref/hono/src/hono-base.ts:348-351` | viola `route.conditional.before_use_case`; HEAD e 304 devem resolver antes do caso de uso |
| `validator` como middleware opt-in | **Rejeitar a forma, adotar a ergonomia** | `_ref/hono/src/validator/validator.ts:128-184` | viola `route.validation.before_effect`; manter `Json<T>`/`Form<T>` tipados, aplicados pelo adaptador |
| `secure-headers` como middleware configurável | **Rejeitar a forma** | `_ref/hono/src/middleware/secure-headers/secure-headers.ts:182` | `route.headers.canonical` exige política derivada no adaptador, não escolhida |
| Helpers de cookie/set-cookie | **Rejeitar a forma** | `_ref/hono/src/helper/cookie/index.ts:99` | `route.cookie.scoped` exige `__Host-`, `HttpOnly`, `Secure`, `SameSite` e valor nunca escolhido pelo chamador |
| `c.json()` com tipo fantasma para inferência de resposta | **Adotar** | `_ref/hono/src/context.ts:797` | em Rust o equivalente é `Json<T>`/`IntoResponse` tipado; já alinhado |
| Cliente RPC tipado (`hc`) | **Adotar como cliente, não como link** | `_ref/hono/src/client/client.ts:151` | complementa `route.link.typed`; gera cliente a partir do mesmo registry |
| `RouteSpec` + `link()` por tipo | **Adotar** | `_ref/hono/src/types.ts:2500-2530` | é exatamente `route.link.typed`, mas Hono não tem builder de URL; nós temos |
| Mapa estático antes da regex | **Adotar como princípio** | `_ref/hono/src/router/reg-exp-router/matcher.ts:17-20` | em Rust: primeira tentativa por path exato no registry antes do matchit |
| Warmup/prepared router | **Adotar como princípio** | `_ref/hono/src/router/reg-exp-router/prepared-router.ts:127-166` | construir a tabela no boot, não na primeira requisição; Rust não precisa do truque da regex |
| `app.route()` / `basePath()` para grupos | **Adotar** | `_ref/hono/src/hono-base.ts:217-270` | grupos são prefixo + subregistry, sem custo de match |
| Verbo não padrão `query` e `all` | **Rejeitar** | `_ref/hono/src/router.ts:17` | HTTP padrão e `METHOD` do manifesto; `ALL` como middleware é o caso útil |

ADRs sugeridos:

- **ADR-1: modelo de middleware.** Cadeia ordenada compartilhada (Hono) vs. camadas axum (nested/layers).
  Define se `routeIndex`-equivalente e params por handler existem.
- **ADR-2: precedência.** Ordem de registro vs. especificidade da rota. Hono escolhe a primeira; `matchit`
  naturalmente escolhe a mais específica.
- **ADR-3: macro mínima de `RouteSpec`.** Se o boilerplate de `PATH` + `Params` justificar um `derive`
  (ou macro declarativa), é a única macro candidata; sem ela a API continua usável.

## 5. Rascunho de API em Rust

Objetivo: a mesma leitura de `app.get('/users/:id', (c) => ...)`, com os invariantes do módulo e sem macro pesada.

```rust
// O contrato existente: path em sintaxe matchit, params em newtypes.
pub trait RouteSpec: sealed::Sealed {
    const METHOD: Method;
    const PATH: &'static str;          // "/users/{id}"
    type Params: FromPath + DeserializeOwned;
    type Body: DeserializeOwned;
    type Output: IntoResponse;
    const AUTH: AuthRequirement;
}

// Uma rota é um tipo; o handler recebe só o que o tipo declara.
pub struct GetUser;
impl RouteSpec for GetUser {
    const METHOD: Method = Method::GET;
    const PATH: &'static str = "/users/{id}";
    type Params = UserId;
    type Body = ();
    type Output = Json<User>;
    const AUTH: AuthRequirement = AuthRequirement::Authenticated(Level::User);
}

// Extração tipada, com erro que ensina.
pub struct Path<T>(pub T);
pub trait FromPath: Sized {
    fn from_path(params: &mut PathParams) -> Result<Self, RouteError>;
}

// Registry fechado no tipo: cada mount devolve um tipo com a rota acumulada.
pub struct Routes<R = ()> { /* router axum + marker R */ }
impl Routes<()> {
    pub fn new() -> Self;
}
impl<R> Routes<R> {
    pub fn mount<S, H>(self, handler: H) -> Routes<(R, S)>
    where S: RouteSpec, H: Handler<S>;

    pub fn nest(self, prefix: &'static str, sub: Routes) -> Self;
    pub fn layer<L>(self, layer: L) -> Self;
    pub fn finish(self) -> Router;      // só fecha se todo RouteSpec estiver montado
}

// Uso: sem macro, encadeado como Hono.
let app = Routes::new()
    .mount::<GetUser, _>(get_user)
    .mount::<CreateUser, _>(create_user)
    .nest("/api", api_routes())
    .finish();

async fn get_user(Path(id): Path<UserId>) -> Json<User> { /* ... */ }

// Link a partir da mesma especificação (route.link.typed).
let uri: Uri = link::<GetUser>(&UserId(42));

// Erro de rota: lista as opções, nunca ação padrão (route.registry.closed).
pub enum RouteError {
    Unmatched { method: Method, path: String, available: &'static [&'static str] },
    InvalidParam { name: &'static str, value: String, expected: &'static str },
    Unauthorized { required: AuthRequirement },
}
impl IntoResponse for RouteError { /* 404/400/401 com a lista de rotas válidas */ }
```

O que torna isso "Hono-like" sem macro:

- Registrar é encadear, e o handler fica colado ao path conceitual (`Routes::mount`).
- O parâmetro chega tipado no handler (`Path<UserId>`), como `c.req.param('id')` chega inferido.
- `nest`/`layer` cobrem `app.route()`/`app.use()`.
- `link::<S>()` é a peça que Hono não tem e o nosso `route.link.typed` exige.
- Um `#[derive(RouteSpec)]` opcional reduziria o boilerplate de `PATH` e `Params`; é a ADR-3, não requisito.

## 6. Riscos e questões abertas

1. **Multimatch vs. match-one.** `matchit` devolve um vencedor; Hono devolve a lista ordenada. Ou adotamos
   cadeia plana (ADR-1), ou expressamos middleware por `nest`/`route_layer` e aceitamos semântica axum.
2. **Precedência.** Se mantivermos match-one, `/users/me` vence `/users/:id` por especificidade. Se adotarmos
   Hono, vence o primeiro registrado. Decidir antes de documentar a API (ADR-2).
3. **Sintaxe de path.** Hono usa `:id`/`:id{re}`; nós usamos `{id}` do matchit. Oferecer `:id` seria DSL e
   violaria `route.no_path_compiler`; confirmar que a ergonomia aceitável é `{id}`.
4. **Boilerplate de newtype.** Sem derive, cada parâmetro exige `impl FromPath`. Medir se isso quebra a
   ergonomia o suficiente para justificar a macro da ADR-3.
5. **Consumo do corpo.** Extractors axum consomem o request; o `Context` Hono é compartilhado e reutilizável.
   Definir o que um middleware pode ler antes do handler e o que é `FromRequestParts` vs. `FromRequest`.
6. **HEAD/304.** Hono executa o GET inteiro. Nosso `route.conditional.before_use_case` exige resolver ETag,
   `If-None-Match` e HEAD no adaptador: o desenho precisa de um ponto explícito antes do registry.
7. **Validação tipada.** `validator` grava no request e é opt-in; nosso `route.validation.before_effect`
   exige que o adaptador valide e descarte campos não declarados. Onde o erro de validação vira resposta?
8. **Cliente tipado.** O RPC de Hono é inferência de tipos TypeScript sobre um `Proxy`; em Rust precisamos de
   trait/generated client. Decidir se `link::<S>()` basta ou se há um `client::<S>()` por operação.
