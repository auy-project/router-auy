# Referência: `axum` + `matchit`

**Fontes fixadas:** `matchit` 0.9.2 (`_ref/matchit/Cargo.toml:2-3`), `axum` 0.8.9 (`_ref/axum/axum/Cargo.toml:2-3`), `axum-extra` 0.12.6 (`_ref/axum/axum-extra/Cargo.toml:8-11`).
**Evidência:** trechos de código e de testes dos clones em `_ref/`. Numa cópia temporária fora de `_ref/`, `cargo test --features __test_helpers --test insert --test match` de `matchit` executou 17 + 27 testes, todos verdes; os números de teste abaixo vêm dessa execução. Nenhum benchmark foi medido neste trabalho: o número de desempenho citado é o publicado pelo upstream.

## 1. Modelo mental

- `matchit` é o **matcher**: uma árvore radix de bytes que associa um path concreto a um valor `T` e a um conjunto de parâmetros capturados.
- `axum` é o **dispatcher**: `Router` guarda rotas de path, `MethodRouter` guarda handlers por verbo HTTP, e `Route` é o serviço final que produz uma `Response`.
- O usuário registra `Router::new().route("/users/{id}", get(handler))`; `{id}` é captura nomeada e `{*rest}` é catch-all (`_ref/matchit/src/lib.rs:20-76`).
- O path nunca é compilado para regex: a estrutura da árvore é o programa de matching, e conflitos ambíguos são recusados na inserção, não resolvidos em tempo de request (`_ref/matchit/src/lib.rs:98-129`).
- Depois do match, `axum` copia as capturas para extensions do request e `Path<T>` as desserializa com `serde` (`_ref/axum/axum/src/routing/url_params.rs:17-60`, `_ref/axum/axum/src/extract/path/mod.rs:162-177`).
- `TypedPath` fecha o elo entre path e tipo: `PATH` é constante, `Display` gera a URI e `FromRequestParts` delega para `Path<Self>` (`_ref/axum/axum-extra/src/routing/typed.rs:217-235`, `_ref/axum/axum-macros/src/typed_path.rs:101-167`).
- Composição é por `nest` (prefixo) e `merge` (união), não por um segundo roteador; `nest` achata as rotas internas no pai e aplica `StripPrefix` (`_ref/axum/axum/src/routing/path_router.rs:135-214`).
- Um path que casa mas não tem o verbo recebe `405` com `Allow`; um path que não casa vai ao fallback/404 (`_ref/axum/axum/src/routing/method_routing.rs:813-834`, `_ref/axum/axum/src/routing/route.rs:173-178`).
- `Router` é clonado em O(1) por `Arc`; depois de compartilhado, a primeira mutação copia as rotas e a árvore `matchit` por copy-on-write (`_ref/axum/axum/src/routing/mod.rs:75-95`, `:166-175`, `_ref/axum/axum/src/routing/path_router.rs:101-104`).
- `with_state` injeta estado global no router e finaliza handlers; estado derivado do request não pertence ali (`_ref/axum/axum/src/routing/mod.rs:515-524`).

## 2. Mecânica central

### 2.1 `matchit`: estrutura

- `Node<T>` contém `prefix: UnescapedRoute` (bytes do prefixo e índices de `{`/`}` escapados), `priority`, `wild_child`, `indices`, `node_type`, `children`, `value: Option<UnsafeCell<T>>` e `remapping` (`_ref/matchit/src/tree.rs:13-41`).
- `NodeType` é `Root`, `Static`, `Param { suffix }` ou `CatchAll` (`_ref/matchit/src/tree.rs:43-67`). `Param { suffix: false }` indica que o único filho é o `/` seguinte e permite caminho rápido; `suffix: true` indica sufixo estático no mesmo segmento (`_ref/matchit/src/tree.rs:49-60`).
- `indices: Vec<u8>` guarda o primeiro byte dos filhos estáticos, em paralelo à ordem deles; a busca de filho é uma varredura linear curta nesse vetor (`_ref/matchit/src/tree.rs:25-32`, `:836-853`).
- `UnescapedRoute` representa `{{`/`}}` como um `{`/`}` real mais um índice marcado como escapado; isso distingue `/{id}` (captura) de `/{{id}}` (literal) (`_ref/matchit/src/escape.rs:8-32`, `_ref/matchit/src/tree.rs:148-149`).

### 2.2 `matchit`: inserção, conflito e precedência

- `Router::insert` converte a rota em `String` e chama `Node::insert` (`_ref/matchit/src/router.rs:40-42`). A conversão aloca; o match posterior é zero-copy.
- Antes de inserir, `normalize_params` troca nomes de parâmetros por `{a}`, `{b}`, … e guarda os nomes originais num `ParamRemapping` preso ao nó com valor (`_ref/matchit/src/tree.rs:1026-1086`). Por isso `/x/{foo}/bar` e `/x/{bar}/bar` são a mesma estrutura e conflitam (`_ref/matchit/tests/insert.rs:345-355`).
- A inserção compara prefixos, divide nós quando o prefixo existente é maior, e recusa rota duplicada quando o path termina num nó que já tem valor (`_ref/matchit/src/tree.rs:142-191`).
- Depois de um nó `Param`, sufixos estáticos viram filhos ordenados por tamanho decrescente (`_ref/matchit/src/tree.rs:202-288`, `:541-558`, `:592-599`). Isso é o que faz o sufixo mais longo vencer: `/fooo/b` casa `/{f}ooo/b`, não `/{f}o/b` (`_ref/matchit/tests/match.rs:675-681`; `/foo/b` estático vence).
- Catch-all só pode terminar a rota: sufixo depois de `{*x}` é `InvalidCatchAll` (`_ref/matchit/src/tree.rs:480-503`; teste `_ref/matchit/tests/insert.rs:268-279`).
- Um segmento aceita no máximo um parâmetro: `/{foo}{bar}` é `InvalidParamSegment` (`_ref/matchit/src/tree.rs:524-527`; teste `_ref/matchit/tests/insert.rs:334-342`).
- Nomes inválidos, chaves desemparelhadas e `{}`/`{*}` vazio são `InvalidParam` (`_ref/matchit/src/tree.rs:1119-1164`; teste `_ref/matchit/tests/insert.rs:323-332`, `:420-429`).
- Precedência declarada: estático primeiro; depois **um** tipo entre parâmetros com sufixo (maior sufixo primeiro), parâmetros com prefixo (maior prefixo primeiro), ou um único parâmetro com prefixo e sufixo; depois **um** entre parâmetro simples e catch-all (`_ref/matchit/src/lib.rs:113-129`). Qualquer outra combinação é ambígua e falha na inserção.
- Catch-all e parâmetro com sufixo sempre conflitam, por detalhe de implementação que o upstream admite poder relaxar (`_ref/matchit/src/lib.rs:128-129`; teste `_ref/matchit/tests/insert.rs:34-90`).
- A prioridade de um nó é incrementada a cada inserção e reordena os filhos; o helper de teste `check_priorities` a compara com o número de valores na subárvore (`_ref/matchit/src/tree.rs:601-621`, `:1006-1023`). Catch-all/wildcard fica sempre por último (`_ref/matchit/src/tree.rs:579-590`).
- Há um limite duro: mais de 26 parâmetros nomeados na mesma rota causa `panic!("Too many route parameters.")`, não erro tipado (`_ref/matchit/src/tree.rs:1078-1081`).

### 2.3 `matchit`: busca e custo

- `Node::at` percorre prefixos com comparação de bytes, desce pelo filho estático cujo primeiro byte casa, e registra em `Skipped` o nó wildcard que ficou para trás (`_ref/matchit/src/tree.rs:794-853`).
- Sem filho estático, tenta o wildcard (sempre o último filho). Para `Param { suffix: false }`, o caminho rápido exige um único filho e corta o parâmetro no próximo `/`; `Some(0)` (segmento vazio) não casa (`_ref/matchit/src/tree.rs:863-911`).
- Para `Param { suffix: true }`, percorre os filhos de sufixo do maior para o menor e só aceita sufixo estritamente menor que o segmento; se nada casar, só aceita valor quando não há `/` restante (`_ref/matchit/src/tree.rs:913-962`).
- Catch-all devolve o valor do nó e empurra o parâmetro com a chave lida do próprio prefixo do nó (`_ref/matchit/src/tree.rs:964-983`).
- Em beco sem saída, faz backtracking para o `Skipped` mais recente cujo path é sufixo do path atual, restaura path/nó e trunca parâmetros (`_ref/matchit/src/tree.rs:989-1002`). Teste que observa isso: `_ref/matchit/tests/match.rs:43-62`.
- `Params` otimiza o caso comum com array inline de 3 parâmetros; só vira `Vec` no quarto (`_ref/matchit/src/params.rs:69-78`, `:137-167`). `truncate` suporta backtracking (`_ref/matchit/src/params.rs:98-103`).
- No match comum não há alocação de parâmetros; `Skipped` é `Vec::new()` e só aloca no primeiro wildcard saltado (`_ref/matchit/src/tree.rs:799-801`, `:843-847`). Chaves e valores são slices emprestados do path e da árvore.
- Memória por nó: `prefix` (Vec + Vec de escapados), `indices` (Vec), `children` (Vec), `remapping` (Vec de Vec) e `value`; vários nós = várias alocações pequenas (`_ref/matchit/src/tree.rs:13-41`). O remapping duplica os nomes de parâmetros por rota (`_ref/matchit/src/tree.rs:1026-1032`).
- Custo de busca: O(bytes do path) no caso típico, com varredura linear curta de filhos e de sufixos; o pior caso inclui backtracking limitado pelos wildcards saltados.
- Benchmark publicado pelo upstream, 130 rotas: `2.4456 µs` por iteração para `matchit`, contra `4.2632 µs` (gonzales), `4.8696 µs` (path-tree), `454.01 µs` (actix) e `421.82 µs` (regex) (`_ref/matchit/README.md:141-167`). Não é medição deste projeto.

### 2.4 `matchit`: API de erro e composição

- `InsertError` é `Conflict { with: String }`, `InvalidParamSegment`, `InvalidParam` ou `InvalidCatchAll`; é `#[non_exhaustive]` (`_ref/matchit/src/error.rs:7-30`).
- `Conflict` tenta reconstruir a rota existente inteira, denormalizando parâmetros, para ensinar o conflito (`_ref/matchit/src/error.rs:55-100`).
- `MatchError` tem só `NotFound` (`_ref/matchit/src/error.rs:137-156`).
- `Router::merge` insere rota por rota e devolve `MergeError(Vec<InsertError>)`; pode haver sucesso parcial, pois as rotas sem conflito já foram inseridas (`_ref/matchit/src/router.rs:141-176`).
- `Router::remove` existe no matcher, mas `axum` não o expõe na API pública de rotas (`_ref/matchit/src/router.rs:102-133`).

### 2.5 `axum`: `Router`, `PathRouter`, `MethodRouter`, `Route`

- `Router<S> { inner: Arc<RouterInner<S>>, finalized: bool }`; `RouterInner` contém `path_router`, `default_fallback` e `catch_all_fallback` (`_ref/axum/axum/src/routing/mod.rs:75-95`). `Clone` só clona o `Arc` (`_ref/axum/axum/src/routing/mod.rs:82-89`).
- `PathRouter<S> { routes: Vec<Endpoint<S>>, node: Arc<Node> }` (`_ref/axum/axum/src/routing/path_router.rs:16-19`). `Node` é `matchit::Router<RouteId>` mais dois `HashMap` (`RouteId ↔ Arc<str>`) para reconstruir o path (`_ref/axum/axum/src/routing/path_router.rs:405-436`).
- `Router::route` valida que o path começa com `/` e chama `PathRouter::route`; erro vira panic com a mensagem de conflito (`_ref/axum/axum/src/routing/path_router.rs:21-29`, `:101-106`; `_ref/axum/axum/src/routing/mod.rs:177-183`).
- Se o path já existe e o endpoint é `MethodRouter`, os dois `MethodRouter` são fundidos; verbo já ocupado gera `Overlapping method route` e panic (`_ref/axum/axum/src/routing/path_router.rs:42-59`, `_ref/axum/axum/src/routing/method_routing.rs:1116-1167`; testes `_ref/axum/axum/src/routing/tests/mod.rs:767-782`).
- `MethodRouter` tem um `MethodEndpoint` por verbo (get, head, delete, options, patch, post, put, trace, connect, query), mais `fallback` e `allow_header` (`_ref/axum/axum/src/routing/method_routing.rs:549-572`).
- `MethodRouter::new` já instala fallback que responde `405 Method Not Allowed` (`_ref/axum/axum/src/routing/method_routing.rs:813-834`). Não existe um tipo público `MethodNotAllowed` em `axum` 0.8.9; o 405 é esse fallback mais o header `Allow`.
- `get(handler)` registra GET **e** HEAD no `Allow`; o dispatch tenta `head` e depois `get` para requisições HEAD, e `RouteFuture` remove o corpo da resposta HEAD no nível superior (`_ref/axum/axum/src/routing/method_routing.rs:900-940`, `:1238-1240`; `_ref/axum/axum/src/routing/route.rs:183-185`).
- `any(handler)` vira fallback e marca `AllowHeader::Skip`; não há `Allow` (`_ref/axum/axum/src/routing/method_routing.rs:510-516`, `:574-596`).
- O header `Allow` é anexado somente em respostas `405` e somente no nível superior (`_ref/axum/axum/src/routing/route.rs:173-178`, `:192-202`). Teste observado: `PATCH /` devolve 405 com `Allow: GET,HEAD,POST` (`_ref/axum/axum/src/routing/tests/mod.rs:213-234`).
- 404: `Router::new` instala `NotFound` como `catch_all_fallback`; se o `PathRouter` não casa, esse serviço responde 404 (`_ref/axum/axum/src/routing/mod.rs:155-164`, `:526-533`, `_ref/axum/axum/src/routing/not_found.rs:11-33`).
- 405: o path casou, então o `MethodRouter` decide; o fallback do `Router` **não** é chamado nesse caso (`_ref/axum/axum/src/docs/routing/fallback.md:25-29`).
- `fallback(handler)` guarda o handler em `catch_all_fallback` **e** registra o mesmo endpoint em `/` e `/{*__private__axum_fallback}` no `PathRouter` (erros ignorados) (`_ref/axum/axum/src/routing/mod.rs:416-428`, `:473-513`). Isso faz o fallback participar das camadas e do matching, mas explica por que ele é um caso especial.
- `merge` funde os path routers rota a rota, funde `MethodRouter` do mesmo path e permite **um** fallback só; dois fallbacks explícitos causam panic (`_ref/axum/axum/src/routing/mod.rs:338-375`; teste `_ref/axum/axum/src/routing/tests/mod.rs:758-765`).
- `nest` recusa `/` e `""`, achata cada rota interna no pai e aplica `StripPrefix` + `SetNestedPath`; o fallback do router interno é descartado (`_ref/axum/axum/src/routing/mod.rs:207-234`, `_ref/axum/axum/src/routing/path_router.rs:135-214`, `:446-464`).
- `nest_service` registra três rotas: `prefix`, `prefix/` e `prefix/{*tail}` (`_ref/axum/axum/src/routing/path_router.rs:216-246`).
- Trailing slash é significativo: `/foo` e `/foo/` são rotas distintas, e `/foo/` não casa `/foo` (`_ref/axum/axum/src/routing/tests/mod.rs:339-363`). `axum-extra::RouterExt::route_with_tsr` adiciona a rota de redirect oposta (`_ref/axum/axum-extra/src/routing/mod.rs:395-463`; testes `:500-553`).
- Wildcard `/{*key}` não casa segmento vazio: `/{*key}` não casa `/`, e `/x/{*key}` não casa `/x` nem `/x/` (`_ref/axum/axum/src/docs/routing/route.md:64-78`).
- `with_state` percorre cada endpoint, converte `BoxedHandler` em `Route` com o estado e marca `finalized = true` (`_ref/axum/axum/src/routing/mod.rs:515-524`, `_ref/axum/axum/src/routing/method_routing.rs:837-851`, `:1340-1346`). O estado é global ao router; autorização derivada da request não pode viver nele (`_ref/axum/axum/src/docs/routing/with_state.md:1-10`).
- `layer` aplica a camada a todas as rotas existentes e ao fallback; `route_layer` faz o mesmo mas entra em panic se não houver rotas (`_ref/axum/axum/src/routing/path_router.rs:248-294`).

### 2.6 Extração de parâmetros: `Path`, `InnerPath`, `TypedPath`

- Após o match, `insert_url_params` filtra parâmetros internos (`__private__axum_nest_tail_param`, `__private__axum_fallback`), percent-decodifica cada valor, cria `Arc<str>` para chave e valor e guarda `UrlParams::Params { params, inner_start }` em extensions (`_ref/axum/axum/src/routing/url_params.rs:7-60`).
- Se um valor não é UTF-8 depois do decode, guarda `InvalidUtf8InPathParam { key }` e `Path` rejeita com 400 (`_ref/axum/axum/src/routing/url_params.rs:12-15`, `:42-44`; `_ref/axum/axum/src/extract/path/mod.rs:596-613`).
- `Path<T>` é `FromRequestParts` e exige `T: DeserializeOwned`; `Option<Path<T>>` devolve `None` quando há zero parâmetros (`_ref/axum/axum/src/extract/path/mod.rs:162-198`).
- O desserializador mapeia struct por **nome de campo** e tupla/sequência por **posição**; `HashMap`/`Vec` capturam todos; `deserialize_option` e `deserialize_ignored_any` são tipos não suportados (`_ref/axum/axum/src/extract/path/de.rs:45-230`; docs `_ref/axum/axum/src/extract/path/mod.rs:80-144`).
- Rejeições: `PathRejection` é `FailedToDeserializePathParams` ou `MissingPathParams` (`_ref/axum/axum/src/extract/rejection.rs:156-160`). Erro de parse de valor é 400; número errado de parâmetros ou tipo não suportado é 500 (`_ref/axum/axum/src/extract/path/mod.rs:428-455`).
- `InnerPath<T>` lê `params[inner_start..]`: só as capturas do router mais interno. `StripPrefix` avança `inner_start` pela contagem de capturas do prefixo aninhado (`_ref/axum/axum/src/extract/path/inner_path.rs:142-207`, `_ref/axum/axum/src/routing/strip_prefix.rs:45-74`).
- `TypedPath` tem `const PATH` e `to_uri`; o derive gera `TypedPath`, `Display` com percent-encoding de cada campo e `FromRequestParts` via `Path<Self>` (`_ref/axum/axum-extra/src/routing/typed.rs:217-235`, `_ref/axum/axum-macros/src/typed_path.rs:101-167`).
- O derive verifica estaticamente que nomes de captura e campos batem; struct unitária não pode ter captura e checa a URI exata (`_ref/axum/axum-macros/src/typed_path.rs:169-272`, `:282-350`).
- `RouterExt::typed_get` usa `P::PATH` e exige que o primeiro argumento do handler seja `P` via `SecondElementIs<P>` (`_ref/axum/axum-extra/src/routing/mod.rs:119-131`, `:295-302`; `_ref/axum/axum-extra/src/routing/typed.rs:330-341`).
- Ordem de extractors: todos os argumentos menos o último precisam ser `FromRequestParts`; só o último pode ser `FromRequest` (corpo). `Path` é `FromRequestParts`, então pode vir antes do extractor de corpo, e só existe um extractor de corpo (`_ref/axum/axum/src/handler/mod.rs:221-262`; `_ref/axum/axum-core/src/extract/mod.rs:43-81`).

### 2.7 Resposta, erro, limites e desempenho

- `Response` é `http::Response<Body>` (`_ref/axum/axum-core/src/response/mod.rs:25`). Handlers, rejeições e fallbacks implementam `IntoResponse` e são normalizados para `Response` antes de sair do `MethodRouter`.
- `HandleErrorLayer` converte o erro de um serviço em resposta; é necessário quando uma camada introduz erro diferente de `Infallible` (`_ref/axum/axum/src/error_handling/mod.rs:23-36`, `:72-140`).
- `DefaultBodyLimit` limita `Bytes`/`String`/`Json`/`Form` a 2 MB por padrão; a camada insere a configuração nas extensions e o extractor a lê. Pode ser global ou por rota (`_ref/axum/axum-core/src/extract/default_body_limit.rs:5-13`, `:76-87`, `:120-133`, `:181-190`, `:193-230`).
- Custo por request no `axum`: match do `matchit` (zero-copy), depois alocação de um `Vec` de parâmetros (quando há capturas), `Arc<str>` para cada chave e cada valor decodificado, inserção em extensions, desserialização `serde` em `Path<T>` (`_ref/axum/axum/src/routing/url_params.rs:17-60`, `_ref/axum/axum/src/util.rs:28-44`).
- `Router::clone` é O(1); mutar um router já compartilhado faz `Arc::try_unwrap` falhar, clona a `Vec` de rotas e, na inserção, `Arc::make_mut` clona o `Node` (árvore `matchit` + mapas) (`_ref/axum/axum/src/routing/mod.rs:166-175`, `_ref/axum/axum/src/routing/path_router.rs:101-104`, `:396-403`).
- `nest` custa O(rotas internas): cada rota interna é clonada, embrulhada em duas camadas e reinserida no `matchit` do pai; aninhamento profundo multiplica rotas e camadas (`_ref/axum/axum/src/routing/path_router.rs:162-214`).
- Despacho de método é linear sobre os campos do `MethodRouter` (até 11 comparações de `Method`), não uma árvore (`_ref/axum/axum/src/routing/method_routing.rs:1200-1257`).

## 3. Decisões do framework e trade-offs

| Decisão | Alternativa descartada | Ganho | Custo | Evidência |
|---|---|---|---|---|
| Árvore radix de bytes com prefixos compartilhados | Lista linear de rotas ou regex | Busca O(path) com poucos ramos; zero-copy | Várias alocações por nó; inserção complexa | `_ref/matchit/src/tree.rs:13-41`, `_ref/matchit/src/lib.rs:131-152` |
| Conflito estrutural recusado na inserção | Primeira rota que casar em runtime | Determinismo e erro cedo; sem ambiguidade silenciosa | Rotas que seriam desambiguáveis por ordem não podem coexistir | `_ref/matchit/src/lib.rs:98-129`, `_ref/matchit/src/tree.rs:179-191` |
| Normalizar nomes de parâmetros com remapping | Guardar nomes crus na árvore | Rotas estruturalmente iguais compartilham nós e conflitam corretamente | Remapping por nó com valor; nomes trocados podem conflitar | `_ref/matchit/src/tree.rs:1026-1086`, `_ref/matchit/tests/insert.rs:345-355` |
| Filhos ordenados por prioridade; estático antes; wildcard por último | Ordem de declaração | Estático vence e o ramo mais populoso é tentado primeiro | Reordenação e rotação de índices na inserção | `_ref/matchit/src/tree.rs:579-621`, `_ref/matchit/tests/match.rs:207-244` |
| Backtracking para wildcard saltado | Falhar no primeiro beco sem saída | Permite sobreposição estático/dinâmico correta | `Skipped` pode alocar e custar no pior caso | `_ref/matchit/src/tree.rs:838-848`, `:989-1002`, `_ref/matchit/tests/match.rs:43-62` |
| `Params` inline para 3 | `Vec` sempre | Sem alocação no caso comum | `Params` maior na stack; quarto parâmetro aloca | `_ref/matchit/src/params.rs:69-78`, `:137-167` |
| `axum` guarda `RouteId` no `matchit` e serviço em `Vec` | Guardar o serviço direto na árvore | Árvore `matchit` leve e compartilhável; serviço indexado em O(1) | Dois mapas extras e um lookup por request | `_ref/axum/axum/src/routing/path_router.rs:16-19`, `:405-436` |
| Path no matcher; verbo no `MethodRouter` | Colocar método na chave do `matchit` | Um match de path; 405 e `Allow` naturais | Despacho linear de método e `MethodRouter` grande | `_ref/axum/axum/src/routing/method_routing.rs:549-572`, `:1200-1257` |
| `nest` achatando rotas + `StripPrefix` | Montar sub-serviço opaco | `uri` interna vê o prefixo removido; `Path`/`OriginalUri` funcionam | Rotas e camadas multiplicadas; fallback interno descartado; capturas externas vazam no `Path` | `_ref/axum/axum/src/routing/path_router.rs:135-214`, `_ref/axum/axum/src/docs/routing/nest.md:33-63` |
| Fallback registrado também como `/` + `/{*...}` | Só campo `catch_all_fallback` | Fallback atravessa camadas e matching normal | Duas fontes de verdade; erros de inserção ignorados | `_ref/axum/axum/src/routing/mod.rs:473-513` |
| `Router` com `Arc<RouterInner>` e COW | Builder mutável ou clone profundo sempre | Clone O(1) para servir e compor | Mutação após compartilhar copia rotas e árvore | `_ref/axum/axum/src/routing/mod.rs:75-89`, `:166-175` |
| `Path<T>` via `serde` | Extração tipada direta por campo | Aceita struct, tupla, mapa, `Vec` e tipos novos | Aceita `String`/`HashMap`; erro vira 400/500 em runtime | `_ref/axum/axum/src/extract/path/mod.rs:162-177`, `_ref/axum/axum/src/extract/path/de.rs:45-230` |
| `TypedPath` com `const PATH` + `Display` + `Path<Self>` | Macro que gera router próprio ou DSL | Path e link vêm do mesmo tipo; percent-encoding; checagem de capturas em compile time | Depende de derive macro e de `Path<T>`; não impede campo `String` | `_ref/axum/axum-extra/src/routing/typed.rs:217-235`, `_ref/axum/axum-macros/src/typed_path.rs:101-167` |
| `DefaultBodyLimit` por extension | Limite rígido global no servidor | Configurável global ou por rota, composto com extractors | Extractors que consomem `Body` diretamente não o aplicam | `_ref/axum/axum-core/src/extract/default_body_limit.rs:5-13`, `:181-190` |

### Comportamentos observados de conflito e precedência

Todos os itens abaixo vêm de asserções de teste existentes (ou do comentário de precedência do upstream, quando indicado); os dois arquivos de teste do `matchit` foram executados verdes numa cópia temporária (17 insert + 27 match).

- Rota idêntica duas vezes: `Conflict` com a própria rota (`_ref/matchit/tests/insert.rs:307-321`).
- Mesmo formato com nome de parâmetro diferente: conflito, porque nomes são normalizados (`_ref/matchit/tests/insert.rs:39-40`, `:345-355`).
- Catch-all sobrepondo parâmetro nomeado: conflito (`/src/{*filepath}` depois `/src/{file}`; `_ref/matchit/tests/insert.rs:44-45`, `:300-301`).
- Catch-all sobrepondo estático: permitido; o estático exato vence e o catch-all pega o resto (`_ref/matchit/tests/insert.rs:282-283`, `:376-407`; `_ref/matchit/tests/match.rs:19-41`, `:293-307`).
- Prefixo e sufixo de parâmetro no mesmo segmento: conflito, independente da ordem (`_ref/matchit/tests/insert.rs:93-135`).
- Estático e parâmetro no mesmo nível: permitido; estático vence (`_ref/matchit/src/lib.rs:100-110`; `_ref/axum/axum/src/docs/routing/route.md:45-51`; `_ref/matchit/tests/match.rs:207-244`).
- Backtracking: um ramo estático é tentado primeiro e, se falhar, o wildcard saltado é recuperado (`_ref/matchit/src/tree.rs:989-1002`; `_ref/matchit/tests/match.rs:43-62`).
- Trailing slash é significativo: `/foo/secret/978/` não casa `/foo/{object}/{id}` (`_ref/matchit/tests/match.rs:357-367`), mas catch-all absorve a barra e captura `secret/978/` (`:385-399`); `/` não casa `/{baz}` (`:535-542`).
- Sufixo mais longo vence entre parâmetros do mesmo segmento; estático exato vence todos (`_ref/matchit/tests/match.rs:627-702`).

## 4. Adotar / rejeitar para o `router-auy`

O norte de ergonomia é o Hono, mas só a **forma** da API: registro encadeado, grupos/base path, composição de sub-apps. O que o Hono faz por DSL de string em runtime não entra, porque `route.no_runtime_path_compiler` declara que `axum`/`matchit`/`PathParams::to_uri()` são a única verdade em runtime (`MODULE.md`) e `route.link.internal_only` proíbe string de URL na UI.

| Item | Decisão | Por quê | ADR? |
|---|---|---|---|
| Semântica de matching do `matchit` (radix, parâmetros, catch-all, backtracking) | **Herdar** | É a base declarada; reimplementar violaria `route.no_runtime_path_compiler` | Não |
| `Router`/`MethodRouter`/`Route` do `axum` | **Herdar** | Já é o contrato do adaptador; `Response`/`IntoResponse` próprios são proibidos (`MODULE.md:52-55`) | Não |
| Conflito de rota na montagem | **Herdar e encapsular**: converter `InsertError`/panic em erro estruturado no `mount`, com a rota conflitante e as operações válidas | `matchit` já ensina o conflito (`_ref/matchit/src/error.rs:55-100`), mas `axum` faz panic (`_ref/axum/axum/src/routing/path_router.rs:101-106`) | Sim: política de erro de montagem (`ADR-router-001`/`ADR-router-002` se tocar a fonte da operação) |
| `Path<T>` cru no handler público | **Rejeitar**; aceitar só newtypes que implementam `TypedPath` + validação (`TypedPath` usa `Path<Self>` por dentro) | `Path<String>`/`HashMap` viola `route.typed.params` (`MODULE.md:19-21`); o `axum` aceita ambos (`_ref/axum/axum/src/extract/path/mod.rs:80-144`) | Não; `ADR-router-003` se mudar a conversão de newtypes |
| `TypedPath` derive como fonte de `PATH` e link | **Herdar** | Um tipo responde path, params e `Display`; `link::<R>` nasce de `RouteSpec` (`_ref/axum/axum-extra/src/routing/typed.rs:217-235`) | Não; `ADR-router-004` decide a API de link |
| `InnerPath` em rotas aninhadas | **Adotar** como padrão do adaptador quando `nest` for usado com prefixo dinâmico; senão `Path` | `Path` inclui capturas do router externo (`_ref/axum/axum/src/docs/routing/nest.md:37-63`), o que pode violar `route.typed.params` | Sim: escolha de extractor em nesting |
| `nest` para grupos/base path | **Herdar com política**: um nível de aninhamento, prefixos estáticos preferidos; documentar que fallback interno não é herdado | Custa O(rotas) e multiplica camadas (`_ref/axum/axum/src/routing/path_router.rs:162-214`; `_ref/axum/axum/src/routing/mod.rs:214-221`) | Sim se mudar a API de grupos |
| `merge` de routers | **Herdar** | União de rotas e um fallback só; útil para compor módulos (`_ref/axum/axum/src/routing/mod.rs:338-375`) | Não |
| 405 + `Allow` | **Herdar** | É comportamento HTTP correto e barato (`_ref/axum/axum/src/routing/route.rs:173-202`) | Não |
| 404/fallback para operação desconhecida | **Substituir na borda do registry**: mapear para `unmatched.operation` com lista de operações válidas; preservar 404/405 do `axum` como transporte | `route.registry.closed` exige falha alta, nunca ação padrão (`MODULE.md:22-24`) | Sim: mapeamento 404/405 → erro de domínio |
| Trailing slash | **Herdar o estrito** (`/foo` ≠ `/foo/`) e só redirecionar com política explícita (`route_with_tsr` ou equivalente próprio) | O `axum` já separa os dois (`_ref/axum/axum/src/routing/tests/mod.rs:339-363`); redirect automático cria 308 e altera cache | Sim: política de redirect |
| `DefaultBodyLimit` | **Herdar**; declarar limite por operação no adaptador | 2 MB padrão e configuração por rota (`_ref/axum/axum-core/src/extract/default_body_limit.rs:5-13`, `:181-190`) | Não, salvo mudar o default |
| `with_state` para estado global | **Herdar com restrição**: nunca guardar autorização derivada do request | O estado é global (`_ref/axum/axum/src/docs/routing/with_state.md:1-10`); autoridade é por requisição (`MODULE.md:54`) | Não |
| `Router::clone` barato / mutação COW | **Adotar como contrato de uso**: construir e finalizar antes de servir; não reconstruir router por request | Clone `Arc` O(1), mutação após clone O(rotas + nós) (`_ref/axum/axum/src/routing/mod.rs:166-175`) | Não |
| `layer` global e `route_layer` | **Herdar**, mas política de autenticação explícita por rota; não confiar em ordem de middleware | a camada também envolve o fallback do `MethodRouter`, então autenticação pode responder 401 antes do 405; teste observa 401 para verbo errado (`_ref/axum/axum/src/routing/method_routing.rs:1054-1068`, `_ref/axum/axum/src/routing/tests/mod.rs:713-739`) | Sim: ordem auth × 405 |
| Regex de path ou DSL tipo `/:id{[0-9]+}` (Hono) | **Rejeitar** | Seria um segundo compilador de paths; `matchit` já recusa tipos e a validação é do adaptador (`_ref/axum/axum/src/docs/routing/route.md:40-46`; `MODULE.md:37-39`) | Não |
| `c.req.param('id')` devolvendo `string` (Hono) | **Rejeitar** | Viola `route.typed.params`; a captura chega como newtype validado | Não |
| Encadeamento e grupos ao estilo Hono | **Adotar só a forma**: métodos encadeados, `merge`/`nest` como grupos, sem path string na UI | Mantém ergonomia sem criar DSL | Não |

**Regra de bolso:** nada que recompile paths entra. O que entra é (a) semântica do `matchit`, (b) tipos de path via `TypedPath`, (c) política de resposta/erro na borda do registry, (d) ergonomia de composição do `axum`.

## 5. Rascunho de API em Rust

```rust
use axum::{extract::FromRequestParts, http::{Method, Uri}, response::IntoResponse, Router};
use axum_extra::{routing::{TypedPath, SecondElementIs}, extract::Path};
use serde::{de::DeserializeOwned, Deserialize};

/// Fonte única da operação: path, verbo, params, corpo, saída e política.
pub trait RouteSpec: sealed::Sealed {
    const PATH: &'static str;
    const METHOD: Method;
    const OP: OperationId;
    type Params: TypedPath + DeserializeOwned;
    type Body: DeserializeOwned;
    type Output: IntoResponse;
    const AUTH: AuthRequirement;
}

/// Monta a operação no router. P:Param deve ser o primeiro argumento do handler.
pub fn mount<R, H, T>(router: Router, handler: H) -> Router
where
    R: RouteSpec,
    H: axum::handler::Handler<T, ()>,
    T: SecondElementIs<R::Params> + 'static;

/// Link interno: mesma fonte de PATH e dos campos do parâmetro.
pub fn link<R: RouteSpec>(params: &R::Params) -> Result<Uri, RouteError>;

/// Registry fechado: operação desconhecida devolve erro com opções válidas.
pub trait RouteRegistry {
    fn resolve(op: OperationId) -> Result<RouteEntry, RouteError>;
}

pub struct RouteEntry {
    pub op: OperationId,
    pub method: Method,
    pub path: &'static str,
}

/// Política derivada no adaptador; o handler não escolhe header/cookie/cache.
pub struct ResponsePolicy { /* headers, cookie, cache */ }

pub fn apply_policy<R: RouteSpec>(router: Router) -> Router;

pub enum Conditional {
    Proceed,
    NotModified { etag: EntityTag },
    HeadOnly,
}

pub fn resolve_conditional<R: RouteSpec>(
    req: &axum::http::Request<axum::body::Body>,
    policy: &ResponsePolicy,
) -> Result<Conditional, RouteError>;

pub enum RouteError {
    UnmatchedOperation { op: OperationId, valid: &'static [OperationId] },
    InvalidParams { op: OperationId, source: axum::extract::rejection::PathRejection },
    PolicyMismatch { op: OperationId },
}
```

Uso mínimo, sem macro própria:

```rust
#[derive(TypedPath, Deserialize)]
#[typed_path("/orders/{id}")]
struct ShowOrder { id: OrderId }

async fn show_order(ShowOrder { id }: ShowOrder) -> impl IntoResponse { /* ... */ }

let router = mount::<ShowOrder, _>(Router::new(), show_order);
let uri = link::<ShowOrder>(&ShowOrder { id: order_id })?;
```

`TypedPath` já garante que `{id}` existe no path e que o campo `id` existe na struct; o newtype `OrderId` faz a validação de domínio (`_ref/axum/axum-macros/src/typed_path.rs:169-272`). Não é preciso um segundo derive.

## 6. Riscos e questões abertas

1. `Path<T>` aceita `String`, `HashMap` e `Vec`; `TypedPath` só checa nomes de captura, não o tipo dos campos. O `trybuild` de `route.typed.params` precisa cobrir campo `String` e captura órfã, não só a assinatura do handler.
2. `nest` com prefixo dinâmico faz `Path` incluir capturas do router externo; decidir `InnerPath` como padrão e testar o caso `/tenants/{tenant}/users/{id}`.
3. `route_layer` de autenticação também envolve o fallback de 405: verbo errado pode devolver 401, não 405 (`_ref/axum/axum/src/routing/method_routing.rs:1054-1068`, `_ref/axum/axum/src/routing/tests/mod.rs:713-739`). Decidir qual erro é contrato.
4. Operação desconhecida hoje cai em 404/405 do `axum`; mapear para `unmatched.operation` sem transformar o fallback em ação de negócio exige decisão de borda.
5. Trailing slash: manter estrito ou adicionar redirect 308? Redirect altera cache, `Location` e testes de golden; qualquer escolha precisa de ADR e teste.
6. `Router::clone` é barato, mas a primeira mutação depois de clonar copia rotas e árvore; construir por request ou clonar antes de finalizar inverte o ganho.
7. `matchit` pode retornar sucesso parcial em `merge` (`_ref/matchit/src/router.rs:163-176`) e o upstream admite relaxar regras de conflito (`_ref/matchit/src/lib.rs:128-129`); validar o registry inteiro antes de publicar e fixar a versão por hash.
8. O limite de 26 parâmetros nomeados é um panic no `matchit`, não erro tipado (`_ref/matchit/src/tree.rs:1078-1081`); o registry deve recusar rotas acima disso antes de chamar `insert`.
