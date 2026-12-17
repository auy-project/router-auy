# FastAPI (e Starlette) como referência

> Evidência: clone `_ref/fastapi` (commit `fa94265`). Starlette é dependência, não clone: as citações `starlette/...` vêm do pacote instalado (o lock do clone resolve `1.7.0` em `_ref/fastapi/uv.lock:3761-3762`; as linhas foram conferidas na cópia local `1.10.0`).

## 1. Modelo mental

- FastAPI não é um roteador: é uma camada declarativa sobre o `Router` do Starlette.
- O usuário declara uma função Python tipada e a registra com `@router.get("/pedidos/{id}")`.
- A assinatura da função é o contrato: dela saem validação, injeção, serialização e documentação.
- `APIRouter` é um grupo reutilizável: prefixo, tags, dependências e respostas herdadas por composição.
- Em tempo de registro, cada operação vira um `APIRoute` com regex de caminho e uma árvore de dependências já analisada.
- Em tempo de requisição, o Starlette varre as rotas em ordem; a primeira que casa entrega o controle.
- O handler lê o corpo, resolve o grafo de dependências, valida parâmetros e chama o endpoint.
- O retorno passa por `response_model` (filtro + validação) e vira `Response`; erros viram `422`, `405` ou `500`.
- O OpenAPI é gerado das mesmas estruturas de rota, não de um arquivo paralelo.
- O preço dessa ergonomia é reflexão em startup, validação em runtime e acoplamento ao Pydantic.

## 2. Mecânica central

### 2.1 Registro: decorator vira objeto de rota

`@router.get(...)` é só um decorator: `get` (`_ref/fastapi/fastapi/routing.py:3666`) delega a `api_route` (`_ref/fastapi/fastapi/routing.py:4448-4475`), cujo decorator chama `add_api_route` (`_ref/fastapi/fastapi/routing.py:3319-3334`). `add_api_route` funde o estado do router (`prefix`, `tags`, `dependencies`, `responses`, `deprecated`) com o da operação, instancia a classe de rota e a anexa à lista (`_ref/fastapi/fastapi/routing.py:3236-3262`). Cada `APIRoute` é uma subclasse de `starlette.routing.Route` (`_ref/fastapi/fastapi/routing.py:1222`), portanto o registro de operações **é** a tabela de roteamento; não há índice separado.

`include_router` não achata as rotas do filho: anexa um `_IncludedRouter` (`_ref/fastapi/fastapi/routing.py:3653`) que guarda o contexto do include (`prefix`, `tags`, `dependencies`, `responses`, ...). Os contextos efetivos são calculados sob demanda e memorizados por versão de rotas (`_ref/fastapi/fastapi/routing.py:1737-1760`), com a versão propagada recursivamente (`_ref/fastapi/fastapi/routing.py:2798-2809`).

### 2.2 Caminho vira regex

`compile_path` transforma `/pedidos/{id:int}` em `^/pedidos/(?P<id>[0-9]+)$`, devolvendo também um formato com `{id}` e o mapa de conversores (`starlette/routing.py:116-173`). O padrão de parâmetro é `PARAM_REGEX` (`starlette/routing.py:111`); nomes duplicados são erro (`starlette/routing.py:155-159`). Os conversores são `str`, `path`, `int`, `float`, `uuid` (`starlette/convertors.py:20-90`), extensíveis por `register_url_convertor` (`starlette/convertors.py:92-93`).

`Route` compila no construtor (`starlette/routing.py:249`), `WebSocketRoute` idem (`starlette/routing.py:334`), e `Mount` compila `path + "/{path:path}"` (`starlette/routing.py:397`). O `APIRoute` do FastAPI recompila o mesmo caminho (`_ref/fastapi/fastapi/routing.py:1114`) porque precisa do `path_format` para OpenAPI e do regex para o `matches`.

O parâmetro é convertido **duas vezes**: o conversor do Starlette atua no match (`starlette/routing.py:255-262`) e o Pydantic valida de novo no adaptador (`_ref/fastapi/fastapi/dependencies/utils.py:817-832`). O tipo do conversor é só a primeira peneira; a regra de negócio vem do `TypeAdapter`.

### 2.3 Ordem de registro é precedência

O laço do Starlette percorre `self.routes` na ordem de registro; o primeiro `Match.FULL` vence, e o primeiro `Match.PARTIAL` é guardado para responder `405` (`starlette/routing.py:697-717`). Não há ranking por especificidade: `/itens/{id}` registrado antes de `/itens/me` sombreia o estático. `Mount` entra na mesma fila, reescrevendo `root_path` e o caminho restante (`starlette/routing.py:403-431`).

O `APIRouter` do FastAPI replica o laço (`_ref/fastapi/fastapi/routing.py:2956-2972`) e acrescenta uma segunda passada de baixa prioridade para rotas de frontend/estáticas (`_ref/fastapi/fastapi/routing.py:3014-3041`). `redirect_slashes` é `True` por padrão (`_ref/fastapi/fastapi/applications.py:399-423`): se nada casar, uma segunda varredura tenta a barra alternativa e responde `307` (`starlette/routing.py:720-733`; `_ref/fastapi/fastapi/routing.py:2980-3005`).

### 2.4 Pipeline de uma requisição

1. **Middleware ASGI.** A pilha é montada em `_ref/fastapi/fastapi/applications.py:1060-1100`: `ServerErrorMiddleware`, telemetria, limite de corpo, middlewares do usuário, `ExceptionMiddleware` e `AsyncExitStackMiddleware`. Ordem de middleware não é autorização.
2. **Match.** O `Router` escolhe a rota e injeta `path_params`, `endpoint` e `route` no `scope` (`starlette/routing.py:700-705`).
3. **Handler pré-compilado.** `APIRoute.__init__` embrulha `get_route_handler()` em `request_response` e no limite de corpo (`_ref/fastapi/fastapi/routing.py:1324-1326`). O closure `get_request_handler` é criado uma vez (`_ref/fastapi/fastapi/routing.py:413-830`).
4. **Corpo.** Formulário ou JSON conforme `content-type` (`_ref/fastapi/fastapi/routing.py:475-500`); JSON inválido vira `RequestValidationError`, outra falha de parse vira `HTTPException(400)` (`_ref/fastapi/fastapi/routing.py:501-527`).
5. **Dependências e parâmetros.** `solve_dependencies` roda em `_ref/fastapi/fastapi/routing.py:535-543` (ver §2.5).
6. **Chamada.** Endpoint assíncrono é aguardado; síncrono vai para threadpool (`_ref/fastapi/fastapi/routing.py:769-777`).
7. **Resposta.** Se o retorno já é `Response`, passa direto; senão `serialize_response` valida contra `response_model` e serializa (`_ref/fastapi/fastapi/routing.py:778-810`; `336-376`).
8. **Erro.** Erros acumulados viram `422` (`_ref/fastapi/fastapi/routing.py:815-822`); exceções sobem para os handlers padrão.

### 2.5 Injeção de dependências

Em startup, `get_dependant` lê a assinatura (`_ref/fastapi/fastapi/dependencies/utils.py:361`), classifica cada parâmetro com `analyze_param` (`364`) e, para cada `Depends`, chama `get_dependant` recursivamente (`398`) e anexa o filho (`408`). A árvore fica no `APIRoute`; não é recalculada por requisição, exceto quando há override.

Em cada requisição, `solve_dependencies` percorre os subdependentes (`_ref/fastapi/fastapi/dependencies/utils.py:724`), resolve recursivamente (`764`), consulta o cache (`783-784`), executa geradores com `AsyncExitStack` (`786-795`; `_solve_generator` em `639-681`), corrotinas (`797-801`) ou síncronos em threadpool (`803-808`), e grava no cache (`811-812`). O cache é **por requisição** e chaveado por identidade do callable + escopos OAuth ordenados + escopo computado (`_ref/fastapi/fastapi/dependencies/models.py:87-101`); `use_cache=True` é o padrão (`_ref/fastapi/fastapi/params.py:792-800`).

Overrides são um dicionário mutável no app (`_ref/fastapi/fastapi/applications.py:986-1005`). Quando existem, o subdependente é reanalisado no meio da requisição com `get_dependant` (`_ref/fastapi/fastapi/dependencies/utils.py:746-762`) — o grafo documentado pode divergir do executado.

Depois das dependências vêm path, query, header e cookie (`_ref/fastapi/fastapi/dependencies/utils.py:817-837`), corpo (`839-848`) e injeções especiais (`Request`, `Response`, `BackgroundTasks`, `SecurityScopes`) (`849-868`).

### 2.6 Parâmetros tipados e validação

`analyze_param` decide a origem do parâmetro quando o usuário não declarou (`_ref/fastapi/fastapi/dependencies/utils.py:458-620`): nome presente no path vira `Path` (`542`), `UploadFile` vira `File`, anotação não escalar vira `Body` (`548`), escalar vira `Query` (`550`). Isso vale até para `GET`: um modelo não escalar vira corpo mesmo em verbo sem corpo.

Cada parâmetro vira um `ModelField` que encapsula um `TypeAdapter` do Pydantic (`_ref/fastapi/fastapi/_compat/v2.py:114-171`); `validate` chama `validate_python` (`173-190`). `request_params_to_args` percorre os campos de uma origem (`_ref/fastapi/fastapi/dependencies/utils.py:1020-1050`), `request_body_to_args` faz o mesmo para corpo e formulário (`1245-1320`), e ausência/default são resolvidos em `_validate_value_with_model_field` (`873-883`). Todos os erros são acumulados com `loc`, não interrompidos no primeiro.

### 2.7 Grupos e aninhamento

`APIRouter(prefix=..., tags=..., dependencies=..., responses=...)` guarda o estado de grupo (`_ref/fastapi/fastapi/routing.py:2741-2746`). No registro, tags são concatenadas, dependências herdadas vêm antes das locais, respostas são sobrescritas pelo filho e `include_in_schema` é conjunção (`_ref/fastapi/fastapi/routing.py:3236-3262`). No include, `_RouterIncludeContext.combine` repete a regra em profundidade (`_ref/fastapi/fastapi/routing.py:1457-1489`), com asserções de prefixo e detecção de ciclo (`_ref/fastapi/fastapi/routing.py:3608-3636`). `Mount` do Starlette é coisa diferente: monta um app ASGI inteiro, não um grupo de operações.

### 2.8 Tratamento de erro

Handlers padrão são registrados com `setdefault`, portanto substituíveis (`_ref/fastapi/fastapi/applications.py:1027-1035`): `HTTPException` vira `{"detail": ...}`, `RequestValidationError` vira `422` com a lista de erros, e erro de validação de resposta vira `500` pelo `ServerErrorMiddleware` (`_ref/fastapi/fastapi/exception_handlers.py:11-39`). Quem captura o quê depende da posição do middleware: exceção no endpoint é do `ExceptionMiddleware`; exceção em middleware do usuário é do `ServerErrorMiddleware`.

### 2.9 OpenAPI como derivado do registro

`app.openapi()` gera na primeira chamada e memoriza; a versão de rotas invalida o cache (`_ref/fastapi/fastapi/applications.py:1113-1146`). `get_openapi` percorre os mesmos `RouteContext`s do dispatch, coleta campos de corpo, resposta e parâmetros da árvore `Dependant` (`_ref/fastapi/fastapi/openapi/utils.py:543-575`), monta o mapa de nomes de modelo e as definições e, por rota, escreve operação, parâmetros, corpo, respostas e segurança (`_ref/fastapi/fastapi/openapi/utils.py:577-663`; `303-534`). O contrato é único na estrutura, mas não hermético: `responses=` acrescenta respostas só documentais, `openapi_extra` escreve JSON livre e `operation_id` duplicado só emite warning (`_ref/fastapi/fastapi/openapi/utils.py:289-300`).

### 2.10 Desempenho: o que é caro e por quê

- **Startup proporcional a rotas × parâmetros × dependências.** Cada `ModelField` constrói um `TypeAdapter` (`_ref/fastapi/fastapi/_compat/v2.py:155-171`) e cada `Depends` dispara introspecção recursiva (`_ref/fastapi/fastapi/dependencies/utils.py:338-425`).
- **OpenAPI é caro mas preguiçoso.** Só é gerado quando pedido, e fica cacheado até a próxima mudança de rotas (`_ref/fastapi/fastapi/applications.py:1127-1146`).
- **Match é O(n) no pior caso.** Uma regex por rota, por passada; com `redirect_slashes` e rotas de baixa prioridade pode haver mais de uma varredura (`starlette/routing.py:697-733`; `_ref/fastapi/fastapi/routing.py:2956-3005`).
- **Cada requisição reconstrói o dicionário de dependências.** O cache não cruza requisições (`_ref/fastapi/fastapi/dependencies/utils.py:720-721`); a chave envolve ordenar escopos (`_ref/fastapi/fastapi/dependencies/models.py:92-101`).
- **Validação é por campo.** Path/query/header/cookie passam pelo `TypeAdapter`, o corpo é parseado como JSON e validado de novo, e a resposta ainda é validada antes de serializar (`_ref/fastapi/fastapi/routing.py:336-376`). Com `response_model` há validação e serialização; sem ele, `jsonable_encoder` percorre o objeto antes do `json.dumps` (`_ref/fastapi/fastapi/routing.py:376-377`).
- **Trabalho síncrono paga threadpool.** Endpoint ou dependência não-corrotina passa por `run_in_threadpool` (`_ref/fastapi/fastapi/routing.py:769-777`; `_ref/fastapi/fastapi/dependencies/utils.py:803-808`).

## 3. Decisões do framework e trade-offs

| Decisão | Alternativa descartada | Ganho | Custo | Evidência |
|---|---|---|---|---|
| A anotação do parâmetro é o contrato | Declarar origem e regra em cada decorator | Uma declaração alimenta validação, injeção, serialização e OpenAPI | Inferência implícita; mudar o tipo muda o fio; modelo não escalar vira corpo até em `GET` | `_ref/fastapi/fastapi/dependencies/utils.py:542-550`, `602` |
| `Depends` declarativo no default ou `Annotated` | Service locator manual (`request.state`) | Composição, override de teste, cache por requisição | Grafo escondido; recursão em startup e por requisição; erros de escopo tardios | `_ref/fastapi/fastapi/dependencies/utils.py:398-408`, `724-812` |
| Dependências `yield` com escopo `function`/`request`/`lifespan` | Teardown explícito em middleware | Setup e limpeza juntos; exceção visível ao gerador | `AsyncExitStack` próprio, distinção de escopo, ciclo de vida complicado com streaming | `_ref/fastapi/fastapi/dependencies/utils.py:639-681`; `_ref/fastapi/fastapi/params.py:792-800` |
| `response_model` filtra, valida e documenta | Serializar o retorno cru | Impede vazamento de campo e detecta quebra de contrato com `500` | Validação + serialização; se inferido do retorno, o padrão é expor todos os campos | `_ref/fastapi/fastapi/routing.py:1169-1200`, `336-376` |
| Erros agregados em um único `422` com `loc` | Falhar no primeiro campo | Cliente corrige tudo de uma vez; erro endereçável | Acumula estado; o erro pode ecoar o `input` recebido | `_ref/fastapi/fastapi/dependencies/utils.py:873-883`; `_ref/fastapi/fastapi/exception_handlers.py:22-28` |
| Prefixo, tags, dependências e respostas herdados por composição | Configurar cada operação isoladamente | Router local reutilizável; política aplicada em um lugar | Regras de merge (concatenar, sobrescrever, conjunção) difíceis de enxergar no ponto final | `_ref/fastapi/fastapi/routing.py:3236-3262`, `1457-1489` |
| `include_router` preguiçoso (`_IncludedRouter`) | Achatar as rotas do filho no pai no include | Reflete mudanças posteriores do filho; mantém identidade e aninhamento | Máquina de contextos efetivos e resolução por requisição; muita cerimônia | `_ref/fastapi/fastapi/routing.py:1722-1810` |
| `dependency_overrides` global e mutável | Override passado por app/requisição | Substituição de uma linha em teste | Estado global; grafo reanalisado em runtime; OpenAPI continua usando o original | `_ref/fastapi/fastapi/applications.py:986-1005`; `_ref/fastapi/fastapi/dependencies/utils.py:746-762` |
| Ordem de registro é precedência | Ranking por especificidade/trie | Implementação mínima e previsível | O(n); sombreamento silencioso; `405` ambíguo; disciplina obrigatória | `starlette/routing.py:697-717` |
| OpenAPI derivado e cacheado | Especificação separada mantida à mão | Estrutura não diverge do dispatch | Geração cara; furos por `responses`, `openapi_extra` e `include_in_schema` | `_ref/fastapi/fastapi/openapi/utils.py:543-663`; `_ref/fastapi/fastapi/applications.py:1113-1146` |
| Sentinela `Default(...)` em vez de `None` | `None` significa “não declarado” | Distingue `None`/`False` explícitos e permite herança | Tipo extra e resolução em cada opção | `_ref/fastapi/fastapi/datastructures.py:158-179` |
| `redirect_slashes=True` | `404` para barra divergente | Ergonomia para usuário e navegador | Segunda varredura; `307` preserva método e corpo; esconde equivalência de rota | `_ref/fastapi/fastapi/applications.py:399-423`; `starlette/routing.py:720-733` |

## 4. Adotar / rejeitar para o router-auy

O norte de ergonomia é o Hono: superfície pequena e óbvia, com semântica rigorosa por baixo. A lição central do FastAPI é **um único registro alimentando matching, contrato e documentação**; o resto precisa ser separado do acidente de Python.

| Elemento | Natureza | Veredito | Conflito / razão | ADR? |
|---|---|---|---|---|
| Assinatura tipada como fonte única do contrato | Ideia | **Adotar**, em tempo de compilação | `RouteSpec` já é isso: `PATH`, `METHOD`, `Params`, `Body`, `Output`, `AUTH`; sem reflexão. | Não |
| Inferência de origem por anotação (`Body`/`Query`/`Path`) | Ideia + acidente de Python dinâmico | **Rejeitar a inferência** | Rust e `TypedPath` tornam a origem explícita no tipo; inferência surpreenderia (corpo em `GET`). | Não |
| `Depends` com grafo, cache por requisição e `yield` | Ideia | **Rejeitar por ora**, preservar extractors do axum | Um segundo grafo de injeção duplicaria o que `Handler`/`FromRequestParts` já fazem; adotar só com gargalo demonstrado. | Se adotar: **sim** (novo contrato público) |
| `dependency_overrides` global | Acidente | **Rejeitar** | Estado mutável global esconde a configuração real; teste deve montar `Router` explicitamente. | Não |
| `response_model` como filtro e validação | Ideia | **Adaptar** | Em Rust o `Output` é o contrato estático; filtragem em runtime seria `ResponsePolicy`, não tipo de retorno. | Não |
| Erros agregados e endereçáveis | Ideia | **Adaptar** | O envelope AIOA exige `code`/`message`/`reproduce`/`hint?`/`retryable?`, não `detail` livre; `route.invalid_params` devolve opções válidas. | Não |
| Prefixo, tags e dependências por grupo | Ideia | **Adaptar com parcimônia** | Metadado de registro é útil; se virar DSL de rotas, fere `route.no_path_compiler`. | Sim, se alterar o contrato público |
| `include_router` preguiçoso e contextos efetivos | Ideia + complexidade de Python | **Rejeitar a maquinaria** | `matchit`/axum compõem `Router`; não precisamos de contextos efetivos por requisição. | Não |
| Ordem de registro como precedência | Acidente do Starlette | **Rejeitar** | `matchit` faz precedência por especificidade; adotar ordem seria um segundo roteador de fato. | Não |
| Regex e conversores de path do Starlette | Acidente histórico | **Rejeitar** | Conflita diretamente com `route.no_path_compiler` e `boundary.imports`. | Não |
| OpenAPI derivado do mesmo registro | Ideia | **Adiar**, mas manter a porta | Um contrato gerado a partir de `RouteSpec` é valioso e perigoso; exige decisão própria de formato e população. | Sim |
| Pydantic como sistema de tipos | Acidente de ecossistema | **Rejeitar** | `serde` + newtypes + validação no adaptador; nada de modelo dinâmico no contrato. | Não |
| `redirect_slashes` implícito | Acidente/ergonomia | **Rejeitar** | Registry fechado e `unmatched.operation`; redirecionar por barra é equivalência escondida. | Não |
| Limite de corpo ilimitado por padrão | Default perigoso | **Rejeitar** | `max_body_size` só existe quando declarado (`_ref/fastapi/fastapi/routing.py:3566-3570`); no router-auy o limite é declarado no adaptador. | Não |
| Autorização por ordem de middleware | Acidente | **Rejeitar** | Invariante `route.registry.closed`: autoridade é por requisição, não posição. | Não |
| WebSocketRoute como irmã da rota HTTP | Ideia do Starlette | **Avaliar depois** | SSR e operações HTTP são o escopo atual; websocket exigiria contrato e testes próprios. | Sim, se entrar |

O que o FastAPI ensina de melhor: o usuário declara o contrato **uma vez**; o framework deriva validação, chamada e documentação. O que ele ensina a evitar: defaults que escondem decisão (corpo em `GET`, resposta inferida, redirect de barra, corpo ilimitado) e um grafo de execução que só existe em runtime.

## 5. Rascunho de API em Rust

Superfície mínima, sem macro própria. `#[derive(TypedPath)]` do `axum-extra` continua sendo o único macro no caminho, e é upstream.

```rust
// Contrato: a operação, o caminho e os tipos; nenhum I/O.
pub trait RouteSpec: sealed::Sealed {
    const OP: OperationId;
    const METHOD: Method;
    const PATH: &'static str;
    const AUTH: AuthRequirement;
    type Params: TypedPath + DeserializeOwned; // newtypes, nunca String/HashMap
    type Body: DeserializeOwned;
    type Output: IntoResponse;
}

// Extensão sobre axum::Router: uma chamada tipada, não uma DSL.
pub trait RouterExt<S = ()> {
    fn route<R, H, T>(self, handler: H) -> Self
    where
        R: RouteSpec,
        H: Handler<T, S>,
        T: 'static;
}
impl<S> RouterExt<S> for Router<S> { /* ... */ }

// Uso: sem string de URL e sem decorator.
let router = Router::new().route::<ShowOrder, _>(show_order);
let uri = link::<ShowOrder>(&ShowOrderParams { id });

// Link nasce da mesma testemunha de path do axum.
pub fn link<R: RouteSpec>(params: &R::Params) -> Uri;

// Registro fechado: uma entrada por operação, erro que lista opções.
pub trait RouteRegistry {
    fn resolve(op: OperationId) -> Result<RouteEntry, RouterError>;
}

// Política derivada no adaptador, nunca escolhida no handler.
pub struct ResponsePolicy {
    pub headers: HeaderSet,
    pub cookie: CookiePolicy,
    pub cache: CachePolicy,
}

pub enum Conditional {
    Fresh,
    NotModified { etag: ETag },
}

// Antes do caso de uso: 304/HEAD não tocam banco nem renderizam.
pub fn resolve_conditional<R: RouteSpec>(
    req: &Request,
    policy: &CachePolicy,
) -> Result<Conditional, RouterError>;
```

O que fica de fora de propósito: decorators, inferência de origem por tipo, árvore de dependências paralela, override global, `Response` própria, parser de path próprio e qualquer macro de rota. O que falta decidir é se `route<R>` deve aceitar um handler cujo `Params` já chega validado por `TypedPath`, ou se a validação de newtype é uma segunda etapa explícita no adaptador; a segunda opção casa com `route.validation.before_effect` e não duplica o extractor.

## 6. Riscos e questões abertas

1. **Conflito de precedência.** `matchit` ordena por especificidade, mas `RouteRegistry` é um conjunto fechado: quem detecta duas operações com o mesmo `METHOD`+`PATH`? Precisa de teste de manifesto, não de macro.
2. **Link sem segundo compilador.** Como `link::<R>()` reusa `TypedPath::to_uri` sem reimplementar path? Se precisar de parse próprio, fere `route.no_path_compiler`.
3. **Validação de corpo.** `serde` valida forma, não regra de domínio. Onde vivem os newtypes de corpo e como o erro vira `route.invalid_params` com `hint` útil?
4. **Injeção.** Os extractors do axum bastam para auth, estado e banco, ou falta cache por requisição? Só medir antes de adotar o modelo do FastAPI.
5. **OpenAPI.** Se um dia existir, é derivado de `RouteSpec` ou de um artefato separado? Qual schema, qual população, e como evitar o furo de `responses`/`openapi_extra`?
6. **`Output` versus política.** Filtragem de campos em runtime é responsabilidade do `ResponsePolicy` ou do tipo de retorno? A decisão muda `LinkBuilder` e golden.
7. **Nesting.** `Router::nest` do axum muda o path efetivo; o registry guarda o path global ou o local? A resposta precisa ser a mesma para link, mount e OpenAPI.
8. **Orçamentos.** Sem reflexão, o custo tende a ser dominado por matching e validação; falta medir `matchit` contra a varredura linear em um número realista de operações para justificar qualquer otimização.
