# Express 5.3.0 como referência

> **Nota de evidência.** O clone `_ref/express` é o Express 5.3.0 e **não contém `lib/router/`**. Desde o Express 5 o roteador é o pacote externo `router@^2.2.0` (`_ref/express/package.json:57`, `_ref/express/lib/express.js:19`, `_ref/express/lib/application.js:26`; histórico em `_ref/express/History.md:271`). Citações `router@2.2.0/...` apontam para esse pacote upstream: são relativas e versionadas, mas não são arquivos do workspace. Toda outra citação é caminho do workspace.

## 1. Modelo mental

1. `app` é uma função chamável com métodos enxertados; toda requisição entra por `app.handle` (`_ref/express/lib/express.js:36-56`, `_ref/express/lib/application.js:152-178`).
2. O roteador é uma **pilha linear ordenada pelo registro**, não uma tabela de rotas nem uma árvore.
3. Cada entrada da pilha é uma `Layer`: ou um middleware de prefixo (`app.use`), ou uma rota (path + método + pilha interna de handlers).
4. O casamento é **regexp por camada**, compilado no registro a partir de path string, `RegExp` ou array de paths.
5. `next()` é a continuação: o handler decide quando chamá-la; sem chamada, a pilha para (ou a requisição fica pendurada).
6. Erro viaja no mesmo canal: `next(err)` muda a pilha para “modo erro” e só handlers de aridade 4 são chamados.
7. `req.params` é um objeto mutável por camada; `req.url` e `req.baseUrl` mudam ao atravessar montagens.
8. Um sub-app é um app montado como middleware, com os protótipos de `req`/`res` trocados durante a chamada.
9. Não há tipagem: path é string, parâmetro é string ou array de strings, erro é qualquer valor JavaScript.
10. O usuário enxerga `app.get/post/use`, `req.params`, `res.send/json` e `next`; o resto é convenção interna.

## 2. Mecânica central

### 2.1 Estruturas de dados

| Estrutura | Campos | Evidência |
|---|---|---|
| `Router` (é uma função) | `stack[]`, `params{}`, `caseSensitive`, `strict`, `mergeParams` | `router@2.2.0/index.js:52-72` |
| `Layer` | `handle`, `keys`, `name`, `params`, `path`, `matchers[]`, `slash`, `route`, `method` | `router@2.2.0/lib/layer.js:32-47` |
| `Route` | `path`, `stack[]`, `methods{}` | `router@2.2.0/lib/route.js:34-41` |
| `req` | `params`, `route`, `baseUrl`, `originalUrl`, `next`, `app`, `res` | `router@2.2.0/index.js:174`, `:183-184`, `:283-287`; `_ref/express/lib/application.js:164-166` |
| `res` | `req`, `locals`, `app` e os helpers enxertados | `_ref/express/lib/application.js:164-175`; `_ref/express/lib/express.js:44-52` |

O `Router` guarda duas coisas distintas: a pilha de camadas e um mapa `params` de nome → lista de callbacks de `app.param`. Cada `Route` guarda sua própria pilha de handlers e um mapa de métodos já registrados.

### 2.2 Registro de rotas

- O `Router` raiz é criado preguiçosamente e lê `case sensitive routing` e `strict routing` das settings do app (`_ref/express/lib/application.js:68-80`).
- `app.use(path?, ...fns)` delega a `router.use`; achata arrays de middleware e, quando o argumento é um app Express (`fn.handle && fn.set`), monta um sub-app em vez de registrar a função crua (`_ref/express/lib/application.js:190-244`).
- `app.get/post/...` passam por `app.route(path)`, que delega a `router.route`, e depois por `route[method](...handlers)` (`_ref/express/lib/application.js:256-258`, `:471-482`). `app.all` registra o mesmo handler para todos os métodos (`_ref/express/lib/application.js:494-503`).
- `router.use` cria `Layer(path, { sensitive, strict: false, end: false }, fn)` e empilha (`router@2.2.0/index.js:390-406`).
- `router.route` cria `Layer(path, { sensitive, strict: router.strict, end: true }, handle)` e empilha; a `Route` interna recebe os verbos (`router@2.2.0/index.js:420-440`).
- Cada verbo de uma `Route` cria outra `Layer('/', {}, fn)` com `method` marcado (`router@2.2.0/lib/route.js:216-240`).
- `app.param(name, fn)` alimenta `router.params[name]` (`_ref/express/lib/application.js:322-334`; `router@2.2.0/index.js:115-141`).

O registro é sempre **append**; não há índice, ordenação por especificidade, nem detecção de conflito. Registrar duas rotas idênticas é legal: a primeira responde e as seguintes só rodam se houver `next()`.

### 2.3 Matching

O algoritmo, por camada visitada:

1. O caminho é extraído de `req.url` com `parseurl` e usado **sem query string** (`router@2.2.0/index.js:224`, `:478`; teste `_ref/express/test/app.router.js:169-180`).
2. `Layer.match(path)` percorre `matchers[]` em ordem; para cada path do array, o primeiro que casar vence (`router@2.2.0/lib/layer.js:188-213`).
3. Se `path === '/'` e a camada é `end: false`, há um atalho: casa qualquer caminho com `path = ''` (`router@2.2.0/lib/layer.js:47`, `:182-187`).
4. Para `RegExp`, o próprio objeto é executado contra o pathname; nomes de grupos de captura são varridos do `source` no registro (`router@2.2.0/lib/layer.js:49-80`). Testes de captura posicional e nomeada em `_ref/express/test/app.router.js:169-215`.
5. Para string, o matcher é `path-to-regexp.match(...)` compilado **uma vez no registro**: `{ sensitive, end, trailing: !strict, decode }` (`router@2.2.0/lib/layer.js:86-91`).
6. Sem `strict`, `loosen()` remove barras finais antes de compilar; com `strict`, a barra é significativa para camadas de rota (`router@2.2.0/lib/layer.js:25`, `:240-247`; comportamento em `_ref/express/test/app.router.js:424-433`, `:436-570`). Camadas de `use` são sempre compiladas com `strict: false` (`router@2.2.0/index.js:398-401`).
7. Case sensitivity é opcional e desligada por default (`_ref/express/test/app.router.js:244-284`).
8. Valores capturados passam por `decodeURIComponent` (`router@2.2.0/lib/layer.js:219-237`). Ver §2.4.
9. Se a camada é de middleware (`end: false`), o prefixo casado é validado na fronteira de segmento (`/` ou fim), removido de `req.url`, e somado a `req.baseUrl` (`router@2.2.0/index.js:304-349`).

A sintaxe de path é a do `path-to-regexp@^8.0.0` declarado pelo router: `:name` captura um segmento, `*name` captura um ou mais segmentos como array, `{...}` torna um trecho opcional; `?`, `+` e regex embutida no path deixaram de ser sintaxe. Evidência observável no clone: `:name` (`_ref/express/test/app.router.js:587-702`), `*user` e `{/*user}` (`:704-780`), `{/:op}` (`:823`; `_ref/express/test/req.route.js:11-27`), ponto literal (`:575-585`) e a migração registrada em `_ref/express/History.md:151-161`.

### 2.4 Parâmetros: não tipados

- `layer.params` é um objeto raso de strings (ou arrays, no wildcard), já decodificado. Não há schema, validação ou conversão.
- `req.params` é **substituído** pelos params da camada por default; `mergeParams: true` copia os params do pai e desloca índices numéricos (`router@2.2.0/index.js:285-287`, `:531-570`). Testes: overwrite `_ref/express/test/app.router.js:288-301`, merge `:303-333`, índices numéricos `:335-381`, valor inválido do pai `:383-400`, restauração `:402-425`.
- `decodeURIComponent` roda **depois** do casamento. `%2F` casa como segmento único mas chega ao handler como `/` (`_ref/express/test/app.router.js:94-105`); `+` não vira espaço (`:119-128`); unicode é decodificado (`:131-141`); `%` malformado vira erro 400 (`:107-116`; `router@2.2.0/lib/layer.js:229-236`).
- `app.param` roda callbacks por nome antes dos handlers da rota, com cache por nome/valor; o callback pode reescrever `req.params[name]` ou chamar `next('route')` (`router@2.2.0/index.js:576-670`; `_ref/express/test/app.param.js:8-30`, `:40-58`, `:60-90`).
- O objeto é mutável e compartilhado dentro da camada. Ao sair do router, `restore` devolve `params`, `baseUrl` e `next` anteriores (`router@2.2.0/index.js:163-171`; `_ref/express/test/app.router.js:12-34`).

### 2.5 Pipeline de dispatch

1. `app.handle` monta o finalizador (`finalhandler` quando não há callback), escreve `X-Powered-By`, liga `req.res`/`res.req`, troca os protótipos para os do app e chama `router.handle` (`_ref/express/lib/application.js:152-178`).
2. `Router.handle` guarda `parentParams`/`parentUrl`, instala `done` com restauração, inicializa `baseUrl`/`originalUrl` e chama `next()` (`router@2.2.0/index.js:163-185`).
3. `next(err)` normaliza `'route'` para `null`, restaura URL/baseUrl alterados, trata `'router'`, fim da pilha e o limite de sincronia (`router@2.2.0/index.js:188-221`).
4. O laço procura a próxima camada que case. Camadas de rota são puladas quando há erro pendente; sem método compatível, a busca continua (`router@2.2.0/index.js:235-281`).
5. Ao casar, grava `req.route`, resolve `req.params`, roda `processParams` e então `trimPrefix` → `handleError` ou `handleRequest` (`router@2.2.0/index.js:283-297`, `:337-343`).
6. A `Route` interna repete o laço sobre seus handlers, filtrando por método (`router@2.2.0/lib/route.js:100-158`).
7. `handleRequest` ignora funções com aridade > 3; `handleError` só aceita aridade exatamente 4 (`router@2.2.0/lib/layer.js:106-112`, `:142-150`).
8. O fim sem resposta cai no `finalhandler` (404) ou no erro acumulado (500) (`_ref/express/lib/application.js:152-157`).
9. O limite de 100 chamadas síncronas seguidas converte a continuação em `setImmediate` para não estourar a pilha (`router@2.2.0/index.js:218-221`; `router@2.2.0/lib/route.js:135-137`).

### 2.6 Middleware, grupos e nesting

- `app.use` casa por **prefixo** e remove o prefixo; `app.get` casa o path inteiro (`end: true`). É a diferença que faz um sub-app “ver” `/` dentro de `/blog`.
- Middleware de erro é o mesmo mecanismo com aridade 4. Se ele chamar `next()` sem argumento, o fluxo normal recomeça; se chamar `next(err)`, o erro segue (`_ref/express/test/app.routes.error.js:25-55`).
- `next('route')` dentro de uma rota abandona os handlers restantes daquela rota e volta ao router; `next('router')` sai do router inteiro (`router@2.2.0/index.js:188-209`; `router@2.2.0/lib/route.js:119-130`; testes `_ref/express/test/app.router.js:848-900`).
- Não há “grupo” declarativo. Agrupamento é `app.use(prefix, subapp)` ou `app.use(prefix, router)`. O sub-app recebe `mountpath`/`parent`, emite `mount`, herda settings e protótipos do pai (`_ref/express/lib/application.js:109-121`, `:226-240`). Testes de montagem: `_ref/express/test/app.use.js:9-115`.
- Durante o sub-app, `req.app` é o filho; ao retornar, o wrapper restaura os protótipos do pai (`_ref/express/lib/application.js:230-238`).

### 2.7 Precedência

Não existe ranqueamento por especificidade. Vence **a primeira camada registrada que casar**, na ordem da pilha. Consequências:

- Middleware registrado antes roda em tudo que vier depois; registrado depois, não (`_ref/express/test/app.router.js:144-166`).
- Uma rota ampla registrada antes sombreia uma rota específica registrada depois, a menos que a primeira chame `next()`.
- Em um array de paths, vence o primeiro path que casar (`router@2.2.0/lib/layer.js:188-213`).
- Método é filtro adicional: `HEAD` cai em `GET` quando não há `HEAD` explícito; `OPTIONS` sem handler gera `Allow` a partir das rotas que casaram (`router@2.2.0/lib/route.js:54-70`, `:78-96`, `:111`; `router@2.2.0/index.js:176-181`, `:461-469`).
- `app.use` com `/` casa tudo; por isso a ordem de middleware é semanticamente decisiva.

### 2.8 Tratamento de erro

- Erro é **qualquer valor**: `Error`, string, número. As strings `'route'` e `'router'` são sentinelas de controle e colidem com erros reais de mesmo valor (`router@2.2.0/index.js:188-209`).
- Erros síncronos lançados por handlers são capturados por `try/catch` e viram `next(err)` (`router@2.2.0/lib/layer.js:151-163`).
- Promises retornadas: rejeição vira `next(error)`; resolução é **ignorada**, não chama `next` (`router@2.2.0/lib/layer.js:155-161`; testes `_ref/express/test/app.router.js:965-1095`).
- Erro em callback assíncrono que não chama `next(err)` não é capturado; a pilha não instala timeout nem captura automática fora do `try/catch` do handler (`router@2.2.0/lib/layer.js:151-163`).
- Sem handler de erro, o `finalhandler` responde 500 e loga (`_ref/express/test/app.routes.error.js:9-23`).
- Erro em handler de erro também é capturado e repropagado (`_ref/express/test/Route.js:223-246`).

### 2.9 Desempenho

- Custo por requisição é **O(n)** no número de camadas registradas: cada `next` varre a pilha até casar; cada camada executa seu regexp. Rotas têm um segundo laço O(h) sobre handlers.
- O regexp é compilado no registro, não por requisição (`router@2.2.0/lib/layer.js:86-93`); esse é o principal acerto de custo.
- Alocações por camada casada: objeto de params, `keys`, e possível cópia em `mergeParams` (`router@2.2.0/index.js:285-287`, `:531-570`).
- `app.use('/')` no topo da pilha é pago por toda requisição; não há índice por método ou prefixo.
- O limite de sincronia 100 troca latência (`setImmediate`) por segurança de pilha (`router@2.2.0/index.js:218-221`).
- O clone não traz benchmark nem medição; nenhum número de latência é afirmado aqui.

## 3. Decisões do framework e trade-offs

| Decisão | Alternativa descartada | Ganho | Custo | Evidência |
|---|---|---|---|---|
| Pilha linear ordenada | Tabela path+método ou trie | Middleware e rotas no mesmo mecanismo; `use` por prefixo sai de graça | Ordem vira semântica; O(n); sombreamento acidental | `router@2.2.0/index.js:235-281`; `_ref/express/test/app.router.js:144-166` |
| `req.params` como objeto dinâmico | Schema/params tipados | Zero cerimônia; funciona com regexp, array e wildcard | Sem validação; mutável; overwrite/merge confuso; índices numéricos | `router@2.2.0/index.js:285-287`, `:531-570`; `_ref/express/test/app.router.js:288-425` |
| Discriminar middleware por aridade | Registro explícito de error handler | API mínima, uma forma de função | Frágil com default/rest/arrow; invisível no callsite; sem tipo de erro | `router@2.2.0/lib/layer.js:106-112`, `:142-150`; `_ref/express/test/Route.js:171-195` |
| Continuação `next()` | Retorno/promise/`await next()` | Funciona com callbacks arbitrários; permite adiar | Double-next possível; resolved promise ignorada; erro async perdido | `router@2.2.0/lib/layer.js:151-161`; `_ref/express/test/app.router.js:965-1095` |
| Sentinelas string `'route'`/`'router'` | Objeto de controle tipado | Minúsculo de implementar | Colide com erro real; semântica obscura | `router@2.2.0/index.js:188-209`; `router@2.2.0/lib/route.js:119-130` |
| Estender protótipos de `req`/`res` por app | Composição explícita ou contexto | `res.send/json`, settings herdadas, sub-app ergonômico | Monkey patch global; referências circulares; troca de protótipo em runtime | `_ref/express/lib/express.js:44-52`; `_ref/express/lib/application.js:164-175`, `:230-238` |
| Montagem por prefixo + sub-app | Composição explícita de routers | Modularidade e reuso imediatos | `req.url` reescrito; `baseUrl`; params sobrescritos; protótipos trocados | `router@2.2.0/index.js:304-349`; `_ref/express/lib/application.js:190-244`; `_ref/express/test/app.use.js:21-115` |
| `path-to-regexp` como compilador de path | Split manual ou matcher próprio | Padrões ricos, opcionais, wildcards, reversibilidade teórica | Dependência com breaking changes; ambiguidade; sem tipo; regexp do usuário pode ser cara | `_ref/express/package.json:57`; `router@2.2.0/lib/layer.js:86-91`; `_ref/express/History.md:151-161` |
| `app.param` como pré-processamento | Validar no handler | DRY; carrega entidade uma vez | Muta params; cache por valor; ordem e `next('route')` surpreendem | `router@2.2.0/index.js:576-670`; `_ref/express/test/app.param.js:8-30` |
| Settings globais mutáveis | Configuração explícita por router | `app.enable(...)` é rápido de usar | Estado global; herança por protótipo; mudanças depois da criação do router não valem | `_ref/express/lib/application.js:68-80`, `:109-121`; `_ref/express/test/app.router.js:256-284` |

**O que o Express acertou em ergonomia.** A assinatura uniforme `(req, res, next)` e a variação `app.get(path, h1, h2, ...)` compõem sem cerimônia; `use(prefix, subapp)` dá modularidade real; `req.params`/`req.route`/`req.baseUrl` tornam o estado da requisição inspecionável; `res.status(201).json(...)` encadeia; `next('route')` é uma escapatória expressiva; `app.param` evita repetição de carregamento. Tudo isso cabe em poucos conceitos.

**O que virou dívida.** A mesma flexibilidade produziu: autoridade por ordem (perigoso para autorização), params sem tipo e mutáveis, dispatch por aridade, pipeline que engole erro assíncrono, sentinelas string, protótipos trocados em runtime, semântica de barra final diferente entre `use` e rota, e uma linguagem de path que muda entre majors. O Express é ótimo como referência de *DX*; é ruim como referência de *contrato*.

## 4. Adotar / rejeitar para o router-auy

Norte de ergonomia: Hono (`app.get('/users/:id', c => ...)`, `app.route('/api', api)`, `app.use('*', mw)`, encadeamento). O router-auy mantém a ergonomia, mas a verdade da rota é `RouteSpec`, não a string de path (ver `MODULE.md:19-42`).

| Tema do Express | Decisão | Fundamento no router-auy | ADR? |
|---|---|---|---|
| `app.get(path, ...handlers)` + encadeamento | **Adotar a forma**, com `mount::<R>(handler)` no lugar do path string | Ergonomia Hono sem DSL de path | Não |
| `app.use(prefix, subapp)` | **Rejeitar prefixo em runtime**; oferecer `merge` de routers e, no máximo, `nest<M: Mount>` com prefixo estático validado | Qualquer junção de prefixo é aritmética de path; `route.no_path_compiler` (`MODULE.md:37-39`) | Sim, se `nest` existir |
| Middleware `(req,res,next)` | **Adotar o conceito** (camadas de política), rejeitando a continuação callback | Política de headers/cache/CSRF precisa de camadas, mas o retorno deve ser tipado | Talvez |
| Error middleware por aridade | **Rejeitar** | Em Rust o erro é `Result`; aridade é invisível e frágil | Não (já fora do contrato) |
| `req.params` mutável | **Rejeitar** | Viola `route.typed.params` (`MODULE.md:19-21`) | Não |
| `path-to-regexp` / sintaxe de path | **Rejeitar** | É exatamente o “roteador, parser de path ou DSL próprios” proibido (`MODULE.md:37-39`) | Não; adotar exigiria revisar o invariante |
| `app.param` mutando capturas | **Rejeitar**; validação no newtype `TryFrom` do adaptador | `route.validation.before_effect` (`MODULE.md:34-36`) | Não |
| `mergeParams` / índices numéricos | **Rejeitar**; cada `RouteSpec` tem `Params` próprio | Captura é newtype, não mapa compartilhado | Não |
| Estender `req`/`res` | **Rejeitar** `Response` própria; usar `IntoResponse` do axum e um contexto tipado mínimo | `MODULE.md:53` | Não |
| `req.route` como introspecção | **Adotar** a ideia, expondo `OperationId`/`RouteSpec` tipados, não o path string | Observabilidade e links; sem string de URL | Não |
| `HEAD` → `GET` e `OPTIONS` automático | **Adotar `HEAD`** (já é invariante); `OPTIONS` só se enumerado do registry | `route.conditional.before_use_case` (`MODULE.md:40-42`) | Sim para `OPTIONS` |
| Ordem como autoridade | **Rejeitar para autorização**; ordem pode existir para política não-autoritativa | `MODULE.md:54` | Não |
| Promise/callback duais | **Rejeitar**; `async` + `Result` é a única forma | Um só caminho de erro | Não |

**Nunca repetir no router-auy:**

1. Autorização decidida pela ordem de registro ou pela posição do middleware.
2. Parâmetro de path chegando ao handler como `String`/`HashMap` mutável.
3. Linguagem de path própria (ou `path-to-regexp`) como fonte da rota.
4. Dispatch de erro por aridade ou por string sentinela (`'route'`, `'router'`).
5. Pipeline callback onde promise resolvida não continua e erro assíncrono some.
6. Protótipos de request/response trocados em runtime ou settings herdadas por mutação.
7. Prefixo de montagem concatenado em runtime e `req.params` sobrescrito/restaurado.
8. `app.param` como lugar de validação ou mutação de capturas.

## 5. Rascunho de API em Rust

Superfície ergonômica mínima, sem macro própria. `TypedPath` já é derivado pelo `axum-extra`; o router não adiciona outra macro.

```rust
// Contrato: RouteSpec é a única verdade da operação.
pub trait RouteSpec: sealed::Sealed {
    const PATH: &'static str;
    const METHOD: http::Method;
    const OP: OperationId;
    type Params: TypedPath + DeserializeOwned; // newtypes, nunca String/HashMap
    type Body: DeserializeOwned;
    type Output: IntoResponse;
    const AUTH: AuthRequirement;              // Public | Authenticated(Level)
}

pub struct Router<S = ()> {
    // axum::Router<S> + RouteRegistry; sem segundo matcher
}

impl<S> Router<S> {
    pub fn new() -> Self;

    /// Registra uma operação do RouteSpec. Forma Hono, sem path string.
    pub fn mount<R, H>(self, handler: H) -> Self
    where
        R: RouteSpec,
        H: axum::handler::Handler<(R::Params, R::Body), S>;

    /// Junta dois routers sem prefixo: os PATHs já são absolutos.
    pub fn merge(self, other: Router<S>) -> Self;

    /// Opcional e sujeito a ADR: prefixo estático, sem linguagem de path.
    pub fn nest<M: Mount>(self, sub: Router<S>) -> Self;

    /// Política de resposta (headers/cookies/cache), nunca autoridade de auth.
    pub fn layer<L>(self, layer: L) -> Self
    where
        L: ResponsePolicyLayer<S>;

    pub fn into_axum(self) -> axum::Router<S>;
}

/// Prefixo estático declarado por um marcador; não é pattern de matching.
pub trait Mount {
    const PREFIX: &'static str;
}

pub trait ResponsePolicyLayer<S>: sealed::Sealed {}

pub fn link<R: RouteSpec>(params: &R::Params) -> Result<http::Uri, LinkError>
where
    R::Params: LinkParams;

pub trait LinkParams: sealed::Sealed {}

pub fn operation<R: RouteSpec>() -> OperationId;

pub struct LinkError { /* code, message, hint com opções válidas */ }
```

Forma de uso:

```rust
let app = Router::new()
    .mount::<GetUser, _>(get_user)
    .mount::<ListUsers, _>(list_users)
    .merge(admin::router())
    .layer(CanonicalHeaders)
    .into_axum();
```

`link` é o ponto que ainda não fecha: `TypedPath` prova o casamento, não a geração reversa. `LinkParams` precisa ser derivado da mesma declaração do `RouteSpec`; qualquer implementação por substituição de string seria um compilador de path disfarçado (§6).

## 6. Riscos e questões abertas

1. **Link reverso sem segundo compilador.** `TypedPath` dá `PATH` e extração, não formatação. Decidir como `link::<R>(&params)` gera URI a partir da mesma verdade sem criar um parser/substituidor de path próprio; se a única saída for interpolar `PATH`, isso conflita com `route.no_path_compiler` e exige ADR.
2. **`nest` vira aritmética de path.** Antes de oferecer `nest<M: Mount>`, provar que prefixo estático não é linguagem de matching, que conflito de PATH é detectado no registry e que `baseUrl`/restauração do Express não são necessários.
3. **Decodificação de captura.** Express decodifica `%2F` para `/` depois do match. Os newtypes do router-auy precisam rejeitar separador, `%`, CRLF e caracteres de controle antes do caso de uso; isso precisa de teste de rejeição além do `trybuild`.
4. **Wildcard e captura órfã.** `matchit` trata wildcard de forma diferente do array do Express. Definir a forma do `Params` para wildcard e cobrir captura órfã/troca de newtype com `trybuild`.
5. **Erro de rota vs rejection do axum.** Toda operação desconhecida deve produzir `unmatched.operation` com opções válidas, nunca o 404 padrão do axum; mapear também rejeições de `TypedPath`/body para o envelope estruturado antes de qualquer efeito.
6. **Ordem de camadas de política.** Se `layer` existir, a ordem não pode conceder autorização. Fixar a regra (políticas comutativas? ordem canônica imposta pelo router?) e um teste que mostre que trocar a ordem não amplia acesso.
7. **Fechamento e colisão do registry.** Onde colisões `PATH`+`METHOD` são detectadas (startup, teste de manifesto, gate) e qual erro lista as operações conflitantes; sem isso, a primeira rota vence por acidente, como no Express.
8. **`HEAD`/`OPTIONS`.** `HEAD` antes do caso de uso já é invariante; decidir se `OPTIONS` automático (como o `Allow` do Express) entra no escopo ou se é política do adaptador, e de onde ele enumera métodos sem um segundo matcher.
