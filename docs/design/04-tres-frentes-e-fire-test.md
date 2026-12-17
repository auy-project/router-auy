# router-auy — três frentes e a prova do fire-test

> **Status: rascunho de desenho, não é contrato.** Norma: `MODULE.md` e `../AIOA-thesis/`.
> Continua [`03-rascunho-inicial.md`](03-rascunho-inicial.md); não o substitui.
> Fontes do framework: [`../FRAMEWORK/docs/design/03-cdn-e-edge.md`](../../FRAMEWORK/docs/design/03-cdn-e-edge.md),
> [`05-desempenho-e-resiliencia.md`](../../FRAMEWORK/docs/design/05-desempenho-e-resiliencia.md),
> [`06-webmcp-e-mcp.md`](../../FRAMEWORK/docs/design/06-webmcp-e-mcp.md),
> [`07-integracao-ia-profunda.md`](../../FRAMEWORK/docs/design/07-integracao-ia-profunda.md).
> Prova de consumo: [`../fire-test/`](../../fire-test/README.md).

## 0. Veredito

Uma operação, N projeções. O registro de operações é a única tabela; HTTP, link, cabeçalhos/cache,
ferramenta MCP/WebMCP e evento AG-UI são projeções dela. O roteador não é uma segunda tabela em
nenhuma frente.

As três frentes pedem a mesma coisa em linguagens diferentes:

| Frente | O que "extremo" significa | O que não é |
|---|---|---|
| **Ergonomia + performance** | declarar a operação uma vez; inferir path, link, validação e cliente; zero trabalho por requisição que o build possa pagar | mais camadas, mais macros, mais configuração |
| **Middleware + auth + CDN** | ordem de autoridade fixa e testada; política HTTP derivada; `304`/`HEAD` antes do caso de uso; cache previsível por classe | middleware global decidindo autorização |
| **IA (MCP/WebMCP/AG-UI)** | mesmas operações viram ferramentas e eventos; origem do manifesto; auth por requisição; orçamento fechado | segundo registro de ferramentas, URL escolhida pelo modelo, "modo IA" com bypass |

O `fire-test` não prova que falta um router melhor. Ele prova que um servidor mínimo, escrito à mão,
já tropeça nas necessidades HTTP que o `router-auy` deve possuir: identidade de asset, condicional,
método, cabeçalhos e limite. A seção §5 as lista.

## 1. Frente A — ergonomia máxima sem pagar em performance

### 1.1 O debate do "decorator"

Em Rust o decorator literal é uma attribute macro na função. As opções reais:

| Forma | Exemplo | Ganho | Custo |
|---|---|---|---|
| **A. Trait explícito + `mount`** | `impl RouteSpec for ShowOrder {…}` e `mount::<ShowOrder, _>(h)` | inspecionável, sem macro, contrato na cara | ~12 linhas por rota; `PATH` pode divergir de `Params` |
| **B. Builder com inferência** | `Routes::new().get(show_order)` | uma linha; path vem do tipo do argumento | inferência pode exigir turbofish; verbo no builder duplica `METHOD` |
| **C. `#[derive(Route)]` no tipo de params** | `#[derive(TypedPath, Route, Deserialize)] #[typed_path("/orders/{id}")] #[route(GET, op = "show_order", auth = user)] struct ShowOrder { id: OrderId }` + `.mount(show_order)` | uma declaração; macro só gera impl de trait; sem registro escondido | um derive a mais; gramática de atributo para manter pequena |
| **D. Attribute macro na função** | `#[route(GET, "/orders/{id}")] async fn show_order(id: OrderId) {…}` | a menor leitura possível | reescreve a função, esconde itens, path e params em lugares diferentes, difícil de inspecionar |
| **E. DSL `routes! { … }`** | `routes! { GET "/x" => h }` | compacto em lote | vira linguagem de path; exatamente o que `route.no_path_compiler` proíbe |

**Recomendação: A como contrato, C como açúcar depois.** A primeira versão usa o trait explícito e
`mount`; o derive entra só quando a mesma declaração já estiver provada por teste. O derive gera
apenas `impl RouteSpec` (e, no caso comum, `type Params = Self`), nunca registro automático, nunca
reescrita de função. D é rejeitado por inspeção; E é rejeitado pelo invariante.

O alvo de leitura, quando C existir:

```rust
#[derive(TypedPath, Route, Deserialize)]
#[typed_path("/orders/{id}")]
#[route(GET, op = "show_order", auth = user, cache = private)]
struct ShowOrder { id: OrderId }        // OrderId valida o domínio no Deserialize

async fn show_order(ShowOrder { id }: ShowOrder) -> Result<Json<Order>, AppError> { /* … */ }

let app = Routes::new()
    .mount(show_order)
    .assets(Assets::from_manifest(include_bytes!("../site/integrity.json")))
    .finish()?;
```

Duas honestidades: (a) `mount(handler)` pode não inferir `R` sem turbofish em todos os casos; isso
se decide com um protótipo de compilação, não por suposição; (b) um mesmo path pode ter `GET` e
`POST` com params iguais e corpos diferentes. Por isso `RouteSpec` é **por operação**, não por tipo
de params: `type Params` pode ser um tipo compartilhado (`OrderPath`) ou `Self`.

### 1.2 Regras de performance que o desenho já fixa

- **Sem lookup de registry no caminho comum.** O handler é monomorfizado por `RouteSpec`; a única
  consulta dinâmica é na borda de erro (404/405) e na projeção de operações.
- **Sem hash de corpo por requisição.** ETag vem de validador declarado ou do manifesto de build,
  nunca de `sha256(body)` calculado a cada request (o `fire-test` faz exatamente isso hoje:
  `../fire-test/app/src/bin/serve.rs:75`).
- **`HEAD`/`304` param antes do caso de uso.** Sem banco, sem render, sem leitura de asset.
- **Sem compressão, minificação ou transcode em runtime.** O build produz variantes; o edge negocia.
- **Asset é chave de manifesto, não caminho de filesystem.** Elimina traversal, `stat` e leitura de
  corpo para responder `HEAD`.
- **Congelar antes de servir.** `Router` clona O(1), mas a primeira mutação depois do clone copia
  rotas e árvore (`docs/ref/axum-matchit.md` §2.5); construir, finalizar e só então compartilhar.
- **Uma extração de params.** `Path`/`TypedPath` do axum uma vez; newtypes por valor; nada de
  reparsear a URI no caso de uso.
- **Streaming com teto declarado.** Corpo limitado por operação; resposta grande servida em stream,
  não `fs::read` inteiro em memória.
- **Medir antes de afirmar.** Nenhum número de latência, alocação ou throughput neste documento é
  resultado; o `auy measure` futuro declara runner, commit e população
  (`../../FRAMEWORK/docs/design/05-desempenho-e-resiliencia.md` §6).

## 2. Frente B — middleware, autenticação, integridade, CDN e edge

### 2.1 Ordem explícita: estágios nomeados, não pilha livre

O axum compõe camadas em cebola: a última adicionada roda primeiro. Isso é explícito no código, mas
frágil como autoridade, e `route_layer` chega a envolver o fallback de `405`, autenticando antes de
o método ser recusado (`docs/ref/axum-matchit.md` §2.5, §6). O `router-auy` substitui a pilha livre
por **estágios fixos**:

| # | Estágio | Efeito | Pode falhar com |
|---|---|---|---|
| 0 | transporte (hyper/tower) | limites de header, timeouts, keep-alive | 400/408/431 |
| 1 | match (`matchit`) | path → operação | `unmatched.operation` |
| 2 | método | `405` + `Allow` | `unmatched.operation` com opções |
| 3 | origem (rotas de agente) | `Origin`/`Sec-Fetch-Site`/`Host` contra o manifesto | `origin.denied` |
| 4 | autenticação | credencial → `auth_auy::Decision` | `auth.unauthenticated` |
| 5 | autorização de destino | no caso de uso/recurso | `auth.forbidden` |
| 6 | params | newtypes validados | `route.invalid_params` |
| 7 | condicional | `If-None-Match`/`If-Modified-Since`/`HEAD` | `304` |
| 8 | integridade da requisição | CSRF, content-type, limite de corpo, forma JSON-RPC | `route.invalid_request` |
| 9 | caso de uso | orçamento, efeito, idempotência | erro do domínio |
| 10 | política de resposta | headers, cookies, cache, ETag | — |
| 11 | projeção/telemetria | redação, trace, log | — |

Regras:

- **Autoridade só em estágio fixo.** Middleware arbitrário do consumidor pode ocupar pontos de
  observação declarados (`before_auth`, `after_auth`, `before_use_case`, `after_use_case`), com
  tipo de entrada e saída que não altera decisão de autorização.
- **Ordem é testada, não implícita.** Um teste troca duas políticas e prova que nenhuma troca
  amplia acesso; outro prova que `405` precede `401` e que `401` precede leitura de corpo.
- **Camadas não concedem.** `layer` global é para tracing, métricas e compressão de resposta;
  autenticação nunca é `route_layer` opaco.

### 2.2 Autenticação

- `AuthRequirement` é **requisito**, não concessão: `Public | Authenticated(Level)`. `Level` é enum
  local mapeado para `Assurance` no root, como já diz `MODULE.md`.
- A **decisão** é `auth-auy::Decision` por requisição: identidade verificada, delegação, assurance,
  escopo. Sem decisão, sem `Level`: `Level` não é credencial.
- O destino autoriza: o caso de uso ou o recurso decide `403`, mesmo depois de `401` resolvido.
- Credencial vem de cookie `__Host-` ou header tipado; nunca de query, path ou corpo.
- Agente não tem caminho preferencial: `Level::Agent` passa pelo mesmo estágio 4 e pelo mesmo
  destino. Presença de sessão não é autoridade.
- CSRF é estágio 8, antes de efeito: token ligado à sessão, checagem de `Origin`, `SameSite` como
  defesa em profundidade, nunca como autorização única.
- Rate limit é política de adaptador/CDN por operação; não é autorização e não substitui orçamento.

### 2.3 Integridade

Integridade tem donos diferentes, e o router não inventa um header:

| Camada | Dono | O que o router faz |
|---|---|---|
| SRI de `<link>`/`<script>` | `auy gen` calcula; `html-auy` emite `Integrity` + `CrossOrigin` | serve bytes corretos, `Content-Type` correto, `nosniff`; nunca calcula SRI por requisição |
| Manifesto de assets | `auy gen` | serve o manifesto como artefato versionado, com cache próprio; valida no build/startup |
| Resposta estática | build | URL com hash no caminho, imutável, ETag do manifesto |
| Requisição de agente | `auth-auy` | mandate/assinatura verificados no root; o router não trata descritor de ferramenta como autorização |
| Documento HTML | `template-auy`/`html-auy` | CSP, `Referrer-Policy`, `nosniff`, `frame-ancestors` canônicos |

O `fire-test` já demonstra a metade do problema: 120 arquivos com `sha256`/`sha384` em
`site/integrity.json`, `<script>`/`<link>` locais com SRI, e imagens cobertas só pelo ETag do servidor
(`../fire-test/README.md`). O que falta é o servidor **servir a partir desse manifesto**, não de um
`fs::read` arbitrário.

### 2.4 ETag, condicional e `HEAD`

- **Fonte do validador é declarada.** Documento SSR: ETag dos bytes canônicos (`CachePlan`); asset:
  hash do manifesto; operação sem corpo: versão declarada. Hash de corpo por requisição é proibido
  no caminho comum.
- **Forte só quando byte-exato.** ETag derivado de versão é fraco (`W/"…"`); ETag de bytes é forte.
  A distinção importa para `If-Match` e para `Range`.
- **`If-None-Match` completo:** lista, `*`, comparação fraca, OWS; nome de header é
  case-insensitive (o `fire-test` compara literalmente `If-None-Match:` e não cobre `*`:
  `../fire-test/app/src/bin/serve.rs:64-66`, `:92`).
- **`If-Match`/`If-Unmodified-Since` antes do efeito** para métodos não seguros: `412` sem caso de uso.
- **`If-Modified-Since`** só como fallback quando não há ETag; data vem do manifesto, não de `mtime`.
- **`304` carrega `ETag`, `Cache-Control`, `Vary` e `Date`; não carrega corpo.** `HEAD` tem os mesmos
  headers de `GET` e nenhum corpo, e não executa o caso de uso.
- **`Range`/`If-Range`** para assets grandes: `Accept-Ranges`, `206`, `Content-Range`; multi-range
  limitado ou recusado.
- **`Vary` é conjunto fechado** derivado de `VaryKey` (`Accept-Encoding`, `Accept-Language`,
  `Sec-CH-*` declarados). Nunca `Vary: Cookie` em cache compartilhado: sessão força `private`.
- **ETag igual entre regiões**: derivado de bytes/manifesto, não de estado do nó.

### 2.5 CDN e edge

| Classe | `Cache-Control` | ETag | Observação |
|---|---|---|---|
| asset com hash no path | `public, max-age=31536000, immutable` | hash do manifesto | pré-comprimido tem ETag próprio |
| documento HTML público | `public, no-cache` (ou `s-maxage` declarado) | bytes canônicos | `Vary` fechado |
| documento com sessão | `private, no-cache` | bytes canônicos | nunca compartilhado |
| manifesto / `sw.js` | `no-cache` | hash do build | URL sem hash |
| mutação / agente | `no-store` | nenhum | SSE e JSON-RPC não são cacheáveis |
| erro | `no-store` | nenhum | envelope estruturado |

- `s-maxage`, `stale-while-revalidate` e `stale-if-error` só quando declarados no plano; o router
  não inventa TTL.
- Headers de provedor (`Surrogate-Control`, `CDN-Cache-Control`) são tradução do adaptador a partir
  do mesmo manifesto, nunca segunda configuração.
- `Age` não é emitido pela origem; `Date` sim.
- `X-Forwarded-*` e `Forwarded` são **dados**: só valem de proxy declarado no root; `Host` é
  validado contra allowlist (proteção contra DNS rebinding em edge local).
- Barra final é estrita; redirect de barra é política explícita, nunca default.
- Path é normalizado uma vez: rejeitar `..`, `%2e`, `\`, NUL e segmentos vazios ambíguos antes do
  match; depois disso o `matchit` é a verdade.
- Compressão é do edge/CDN; a origem emite `Vary: Accept-Encoding` e variantes pré-comprimidas com
  ETag próprio.
- `Set-Cookie` nunca em resposta cacheável; presença de cookie de sessão força `private`.
- Early hints (`103`) são otimização opcional do adaptador, não contrato.
- Pré-comprimidos (`br`/`zstd`/`gzip`) com ETag por variante; quando a resposta é streaming, o proxy
  na frente não pode bufferizar (`flush_interval -1` no Caddy).
- 0-RTT do QUIC não é autoridade: `remote_ip` em request 0-RTT pode exigir `425`; IP de request não
  é identidade.
- Timeouts de header e corpo no edge contra slowloris; `max_header_size` declarado.
- `Sec-Fetch-Site`/`Mode`/`Dest` são dados úteis para resource isolation, nunca autorização.
- HSTS é do edge; CORP, COOP e Permissions-Policy são candidatos a cabeçalho canônico e exigem ADR,
  porque o conjunto de `MODULE.md` é fechado.

### 2.6 O que o `fire-test` prova e o que falta

`../fire-test/app/src/bin/serve.rs` é um servidor estático de 113 linhas: resolve o path no
filesystem, lê o arquivo inteiro, calcula `sha256`, monta `CachePlan`, responde `304` ou `200`, e
omite o corpo em `HEAD`. Ele acerta o essencial do caminho quente (ETag estável, `304`, asset
imutável) e expõe as lacunas:

| Achado | Evidência | Necessidade no router |
|---|---|---|
| `resolve` concatena path do request sem normalizar nem conter na raiz | `serve.rs:38-48` | asset por chave de manifesto; se houver filesystem, canonicalizar e provar contenção |
| Header procurado como `If-None-Match:` literal | `serve.rs:64-66` | parsing HTTP tipado e case-insensitive |
| `HEAD` lê e hasheia o corpo antes de não escrever | `serve.rs:72-75`, `:99-101` | metadados do manifesto; `HEAD` sem leitura de corpo |
| ETag = `sha256` do corpo a cada request | `serve.rs:75` | ETag pré-computado; sem hash por request |
| Sem `Vary`, `If-Modified-Since`, `*`, comparação fraca, `If-Match` | `serve.rs:92` | motor condicional RFC 9110 |
| Qualquer método devolve `200` | `serve.rs:60-63` | allowlist `GET`/`HEAD`, `405` + `Allow` |
| `404` sem headers de segurança nem envelope | `serve.rs:71` | erro estruturado + política canônica |
| `Cache-Control` por prefixo hardcoded (`/V2/assets/`), público para o resto | `serve.rs:81-85` | classe por operação/asset; `private` por default |
| Só `nosniff`, só no `200`; sem CSP/Referrer-Policy/frame-ancestors | `serve.rs:97` | política canônica derivada |
| Arquivo inteiro em memória; sem keep-alive; thread por conexão; sem timeout/limite | `serve.rs:50-101` | streaming, limites e orçamento |
| Sem `Range`, sem variantes comprimidas | — | suporte a assets grandes e `Vary` |
| `integrity.json` é só mais um arquivo | `site/integrity.json` | manifesto é contrato de build verificado |

O `fire-test` também fixa uma lição de fronteira: `CachePlan`, `CacheClass`, `VaryKey`, `Sha256` e
`CspPlan` vivem hoje em `template-auy` (`../template-auy/crates/template-auy/src/cache.rs:8-190`).
O `router-auy` não pode depender de `template-auy` (`MODULE.md` §Fronteira). Ou o root converte
`CachePlan` em `router_auy::CachePolicy`, ou esses tipos neutros migram para um contrato compartilhado
com ADR. A primeira opção não cria crate; a segunda evita duas verdades. Decisão pendente, com teste
de equivalência obrigatório em qualquer caso.

## 3. Frente C — IA: MCP, WebMCP e AG-UI

### 3.1 Regra

O registro de operações já é o registro de ferramentas. `toolname` é `OperationId`; o schema de
entrada é `Input`; a descrição é derivada do `MODULE.md`; a classe de efeito é declarada na operação.
MCP, WebMCP e AG-UI são **adaptadores de projeção**, não donos de nada.

O `router-auy` possui: endpoint same-origin, política de origem, forma das rotas de agente, orçamento
de SSE, estágio de auth, mapeamento de erro e limites. O adaptador (`rmcp`, SDK AG-UI, navegador)
possui a serialização do protocolo. Versão de protocolo é fixada no adaptador, não no contrato.

### 3.2 As três projeções

| Projeção | Rota | Regra de borda |
|---|---|---|
| **MCP backend** | `POST` JSON-RPC (e `GET` SSE de sessão, `DELETE` de término no Streamable HTTP) | `tools/list` deriva do registry filtrado por origem e decisão de auth; `tools/call` valida `Input` antes do caso de uso; `Mcp-Session-Id` é opaco; ferramenta fora do registry falha com `unmatched.operation` e opções |
| **WebMCP página** | `GET` HTML same-origin | forma declarativa: `toolname`/`tooldescription`/`toolparamdescription`/`toolautosubmit` emitidos pelo `html-auy`; `agentInvoked`/`respondWith` no submit; `toolactivated`/`toolcancel`; pseudo-classes `:tool-form-active`/`:tool-submit-active`; `Permissions-Policy: tools=(self)`; iframe cross-origin exige `allow="tools"` e `exposedTo` (dono) + `fromOrigins` (chamador); nome 1–128 `[A-Za-z0-9_.-]`; nenhuma lista imperativa paralela; origem do manifesto; `frame-ancestors` impede embutir em origem alheia |
| **AG-UI stream** | `GET` SSE same-origin | `AgentEvent` é enum fechado; `tool.proposed` referencia `OperationId`; evento nunca executa ferramenta; `interrupt.requested` abre HITL, não efeito |

### 3.3 Origem, auth e orçamento

- `OriginPolicy { allowed }` é derivada do manifesto, nunca do request. `Origin`,
  `Sec-Fetch-Site`, `Referer` e `Host` são dados; `null` e origem desconhecida são recusados. CORS
  não é autorização.
- Toda chamada passa por `auth-auy::Decision`; não existe "rota de IA" pública por conveniência.
  `Level::Agent` exige delegação, escopo e assurance como qualquer identidade.
- Orçamento é campo de contrato, não configuração solta: corpo máximo, passos, eventos SSE,
  duração, tokens/custo quando houver modelo no loop. Estouro é erro estruturado
  (`budget_exhausted`), não truncamento silencioso.
- SSE: `heartbeat`, `id` de evento, replay limitado por `Last-Event-ID`, teto de eventos e duração,
  backpressure **fechada** (fila cheia emite erro e encerra), cancelamento libera recurso.
- Redação antes de qualquer projeção: prompt, resultado de ferramenta e documento recuperado nunca
  vão para golden, `ctx` ou log crus.
- Efeito consequente declara `EffectClass` e exige `dry-run` + diff nomeado + confirmação humana;
  agente não se autoconfirma e retomada é idempotente por `confirmation_id`.
- WebMCP: metadados e saída são conteúdo não confiável para o modelo; usar `untrustedContentHint`
  em UGC e orçar descrição (≤ 500 caracteres), parâmetro (≤ 150), nome (≤ 30) e saída (≤ 1,5 KB)
  para reduzir injeção e sobre-parametrização.
- `readOnlyHint` só em ferramenta sem efeito. O agente herda a sessão do usuário: efeito consequente
  exige a mesma confirmação da UI e a mesma `auth-auy::Decision`.
- `exposedTo` só para origins seguras e de confiança; até ferramenta de leitura pode revelar dados
  do usuário.
- Ferramentas WebMCP vivem no documento: sem persistência entre navegações, e o BFCache as mantém
  indisponíveis enquanto o documento não estiver fully active.

### 3.4 Forma mínima

`AgentRoute` não é um segundo roteador: é uma política sobre `RouteSpec`.

```rust
pub enum AgentProtocol { Mcp, WebMcp, AgUi }

pub trait AgentSpec: RouteSpec {
    const PROTOCOL: AgentProtocol;
    const EFFECT: Option<EffectClass> = None;
    type Origin: OriginPolicySpec;
    type Stream: StreamPolicySpec;      // SsePolicy para AgUi; () para os demais
}

// mesmo builder, projeção adicional
Routes::new()
    .mount(mcp_handler)                 // RouteSpec comum
    .agent::<McpEndpoint, _>(mcp_handler)
    .agent::<AgUiStream, _>(agui_handler)
    .finish()?;
```

O schema JSON de ferramenta é projeção de build (`auy gen`), não dependência de runtime do router;
`rmcp` e os tipos AG-UI ficam no adaptador. O router conhece `OperationId`, `OriginPolicy`,
`SsePolicy` e `Budget`; não conhece `rmcp`, Pydantic ou o vocabulário do protocolo.

## 4. Necessidades consolidadas

Ordem de dependência, não de desejo. P0 fecha o caminho mínimo; P1 só com consumidor real.

| ID | Necessidade | Frente | Prova mínima |
|---|---|---|---|
| N1 | `RouteSpec` por operação + `Routes` encadeado + `finish()` falível | A | `dispatch.unknown_operation_fails_loud`; `route_conflict_names_opponent` |
| N2 | Params `TypedPath` com newtypes e rejeição no envelope | A/B | `ui.path_string_rejected`; `boundary.input_before_use_case` |
| N3 | Link reverso via `TypedPath::to_uri`, sem segundo compilador | A | `link.renamed_route_breaks_compile` |
| N4 | Motor condicional: ETag declarado, `If-None-Match`, `If-Modified-Since`, `If-Match`, `HEAD`, `Range` | B | `cache.conditional_skips_use_case`; `head.skips_use_case_and_body` |
| N5 | Asset route por manifesto fechado, com metadados pré-computados | B | `assets.unknown_key_404`; `assets.path_traversal_rejected` |
| N6 | Política de resposta: CSP, Referrer-Policy, nosniff, frame-ancestors, cookies, classes de cache, `Vary` fechado | B | `headers.canonical_order`; `cookie.scoped_by_root` |
| N7 | Estágios explícitos + auth por requisição + CSRF + origem | B | `auth.order_does_not_grant`; `origin.denied`; `csrf.before_effect` |
| N8 | Mapeamento `404`/`405` → envelope com opções | B | `dispatch.unknown_operation_fails_loud` |
| N9 | Limites, timeouts, streaming e orçamento por operação | A/B | `budget.exceeded_before_effect` |
| N10 | Projeção MCP: `tools/list` do registry, `tools/call` validado, sessão opaca | C | `mcp.tool_outside_registry`; `mcp.session_not_authority` |
| N11 | Projeção AG-UI: SSE orçado, replay limitado, backpressure fechada | C | `agent.sse_budget_closes`; `agent.event_never_executes_tool` |
| N12 | HITL: confirmação humana, diff nomeado, retomada idempotente | C | `hitl.agent_cannot_self_confirm`; `hitl.resume_no_duplicate_effect` |
| N13 | Adaptador de manifesto CDN + equivalência `CachePlan` | B | `cdn.rules_from_manifest`; `cache.plan_equivalent` |
| N14 | Migrar o `fire-test` do servidor à mão para consumir `router-auy` | prova | mesmo `304`/pintura/idempotência, com os achados de §2.6 fechados |

## 5. ADRs que esta frente abre

| ID | Gatilho | Alternativa real |
|---|---|---|
| `ADR-router-009` | `#[derive(Route)]` | sem macro (A) vs. derive (C) vs. attribute macro (D) |
| `ADR-router-010` | Asset por manifesto | manifesto fechado vs. filesystem contido |
| `ADR-router-011` | Fronteira de `CachePlan` | conversão no root vs. contrato neutro compartilhado |
| `ADR-router-012` | Origem de rotas de agente | same-origin default vs. allowlist do manifesto |
| `ADR-router-013` | SSE | orçamento, replay e backpressure fechada |
| `ADR-router-014` | HITL | máquina de estado e retomada idempotente |
| `ADR-router-015` | Versão de protocolo | pin no adaptador, nunca no núcleo |

As ADRs 001–008 de [`03-rascunho-inicial.md`](03-rascunho-inicial.md) §7 continuam válidas; esta
tabela só acrescenta as que nascem das três frentes.

## 6. Limites honestos

- Nada aqui foi medido. Não há benchmark, p50, alocação por request nem ganho de cache comprovado.
- O `fire-test` é uma prova de consumo de `html-auy`/`template-auy`, não um router; os achados de
  §2.6 vêm de leitura do código, não de um teste adversarial executado.
- `matchit`/`axum` podem mudar precedência, conflito e custo entre versões; fixar por hash e testar.
- `304` correto não prova cache hit rate em CDN; `Vary` fechado não prova que o provedor obedece.
- CSP, SRI, `SameSite` e `frame-ancestors` reduzem superfície; não provam resistência a ataque real.
- WebMCP é experimental; MCP, AG-UI e AP2 mudam de versão. O adaptador é fixado; o núcleo não os
  conhece.
- Auth decidida por requisição não substitui autorização de destino nem confirmação humana.
- Protocolo de schema de ferramenta (JSON Schema) é projeção de build; nenhuma promessa de que o
  modelo entende o schema.

## 7. Próximo passo

Escrever os testes vermelhos antes de qualquer implementação, nesta ordem: `dispatch.unknown_operation_fails_loud`,
`route_conflict_names_opponent`, `cache.conditional_skips_use_case`, `head.skips_use_case_and_body`,
`assets.path_traversal_rejected`, `auth.order_does_not_grant`, `origin.denied`, `agent.sse_budget_closes`.
No mesmo diff, decidir `ADR-router-001` (fonte da operação), `ADR-router-005` (validador de ETag),
`ADR-router-009` (derive) e `ADR-router-010` (asset por manifesto). Sem isso, o crate nasce com a
forma errada e a prova vem depois.

## 8. Runtime assíncrono e a meta de 10–20 mil req/s

**Recomendação:** Tokio multi-thread no binário/adaptador; nenhum tipo de runtime no contrato. O
`router-auy` é biblioteca sobre `axum`/`tower`; o composition root decide `#[tokio::main]`.
`axum::serve` é Tokio; o `Router` como `Service` não é.

**Por que Tokio:** work-stealing, timers, I/O assíncrono, `spawn_blocking` e o ecossistema
`hyper`/`tower`. Isso não é garantia de throughput.

**A conta honesta (inferência, não medição):** pela lei de Little, concorrência = rps × latência.
20 mil × 5 ms = 100 requisições em voo; 20 mil × 50 ms = 1.000. Em CPU: 20 mil × 1 ms = 20 núcleos;
20 mil × 10 ms = 200 núcleos. Render SSR é CPU. Logo, 20 mil req/s num único servidor só é
defensável se o trabalho de origem por requisição ficar abaixo de ~1 ms e a maioria for absorvida
por CDN, `304` e asset imutável.

**Regras que maximizam a entrega:**

1. runtime multi-thread no binário, workers = núcleos disponíveis; `max_blocking_threads` limitado;
2. nada de blocking no async: sem `fs::read`, `sha256` de corpo ou DB síncrono no handler; asset vem
   do manifesto em memória, o resto usa `spawn_blocking` com orçamento ou API async;
3. sem `spawn` por requisição: `hyper` já dirige a conexão; tarefa extra é alocação e perda de
   backpressure;
4. tudo limitado: corpo, concorrência, tempo e fila (`tower::limit`, load shed, timeout); sem
   limite, a latência explode antes de o erro aparecer;
5. zero-copy: `Bytes`, ETag pré-computado, sem clonar corpo;
6. keep-alive e HTTP/2; TLS terminado no edge/CDN; `TCP_NODELAY`, backlog e `ulimit` dimensionados;
7. estado compartilhado imutável (`Arc`), sem lock global no caminho quente;
8. telemetria amostrada; nunca `Debug` de request por requisição;
9. shutdown gracioso;
10. medir com carga fixada: `oha`/`wrk`, p50/p95/p99, erro, CPU, RSS, alocações, runner e commit.

**O que não garante:** Tokio não acelera CPU; async só sobrepõe I/O. Se o caso de uso renderiza,
20 mil req/s é problema de CPU e cache, não de executor. Escala horizontal e CDN são parte da
resposta.

**O `fire-test` como antimodelo:** `serve.rs` é thread por conexão, I/O bloqueante, hash por
requisição e arquivo inteiro em memória. É correto como prova, mas sob 20 mil req/s enfileira no
blocking pool e no sistema operacional. O manifesto de assets remove I/O e hash do caminho.
