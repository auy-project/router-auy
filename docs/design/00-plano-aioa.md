# router-auy — plano AIOA

**Status: rascunho, não é contrato.** Nada abaixo é resultado medido: os comandos são propostos para execução quando o crate existir. Norma: `AIOA-thesis/AGENTS.md:15`, `AIOA-thesis/AGENTS.md:182-193`, `AIOA-thesis/SKILL.md:14`, `AIOA-thesis/SKILL.md:17-25`.

## 1) Estado e critério de pronto para ser membro AIOA

**Estado em 2026-12-17:** o crate `router-auy` existe (`src/`), com gate local em `tools/verify.sh`; o que segue descreve o plano de adesão e pode estar defasado em relação a `MODULE.md`, que é a verdade. `MODULE.md` declara `id: route`, `token: route-spec`, `owner: auy-router`, `public`, `data`, `commands`, `read_first` e `invariants` (`MODULE.md:1-43`); `README.md:3` classifica o projeto como proposta de fase de desenho. `read_first: [MODULE.md, route.contract, mount.rs, mount.test, headers.rs]` nomeia quatro arquivos inexistentes. Não há crate, `RouteSpec`, `trybuild`, registry, golden, sidecar, índice, ADR ou medição. Portanto **router-auy não é módulo AIOA hoje**.

**O que precisa existir para virar membro:**

- **Unidade e papéis:** um dono (`auy-router`), um token (`route-spec`), uma fronteira: operação → rota tipada → links/headers/cookies canônicos sobre axum; sem regra de negócio, HTML, CSS ou banco (`README.md:7-11`, `AIOA-thesis/AGENTS.md:30-33`). Contrato (`RouteSpec`, `RouteRegistry`, `LinkBuilder`, `ResponsePolicy`), casos de uso por verbo (`mount`, `link`, `apply_policy`, `resolve_conditional`), mundo (adaptador axum) e prova colocalizada. `MODULE.md` é o único lugar com front matter; proibido `security.*` e `a11y.capabilities` (`AIOA-thesis/AGENTS.md:33`, `AIOA-thesis/AGENTS.md:41`).
- **Oito perguntas em ≤ 5 arquivos:** `MODULE.md`, `route.contract`, `mount.rs`, `mount.test`, `headers.rs` precisam responder entrada pública, operação principal, onde ficam os testes, comando que verifica, de quem se depende, os meios de perceber/operar/compreender/verificar, quem é excluído nesta camada e a fronteira de confiança (`AIOA-thesis/AGENTS.md:15-27`). **Ponto em aberto:** os casos `trybuild` (captura órfã, verbo errado, troca de newtypes) e o teste de conflito global precisam caber nesses cinco arquivos; se exigirem fixtures próprias, abrir `tests/` com gatilho medido, comando que conta e decisão ligada ao diff (`AIOA-thesis/AGENTS.md:34`).
- **Gates:** 14 gates base em ordem fixa, falhas acumuladas (`AIOA-thesis/AGENTS.md:119-128`, `AIOA-thesis/SKILL.md:213-225`); `secrets.absent` quando houver CLI e golden de `route`; `semantic.contract`/`semantic.exhaustive`/`evidence.semantic` se a superfície gerada for produto. `repo verify module=route` é o único sinal de pronto; teste verde fora dele é informação (`AIOA-thesis/AGENTS.md:36`). Gate novo (por exemplo `trybuild.compile_fail`) só com sinal observável, erro acionável, população beneficiada, teste de remoção e linha de base; ID histórico só se constar em `tese/19-catalogo-de-gates.md` (`AIOA-thesis/SKILL.md:225`).
- **Golden e orçamentos:** golden e sidecar gerados por `repo gen`, nunca editados à mão; sidecar com exatamente oito chaves em ordem fixa e `golden_sha256` do `.json` (`AIOA-thesis/AGENTS.md:166-170`, `AIOA-thesis/SKILL.md:202-212`). Sem caminho absoluto, URL escolhida pelo chamador, valor de cookie, timestamp gerado ou id aleatório em golden/ctx (`AIOA-thesis/AGENTS.md:43`). Limites: ≤ 5 arquivos, `ctx --brief` ≤ 12.288 bytes, `ctx` < 1 s, `verify --strict` < 60 s, duas execuções idênticas; três costuras no máximo (`AIOA-thesis/AGENTS.md:70`, `AIOA-thesis/AGENTS.md:174-179`).
- **ADR:** obrigatória quando mudar contrato público, abrir costura extra, introduzir gate/padrão/DSL (aqui: **nenhum DSL de rotas** é default), criar porta de persistência/telemetria ou afrouxar default seguro (`AIOA-thesis/AGENTS.md:79-85`, `AIOA-thesis/SKILL.md:227-239`). IDs na seção 4 são reservas, não documentos existentes.

## 2) O que precisa ser LEVANTADO

| Item | O que levantar | Onde/por quê |
|---|---|---|
| Dono/token | Confirmar `owner: auy-router` e unicidade de `token: route-spec`; nomear quem publica o registry fechado e quem aprova mudança de header/cookie | `MODULE.md:2-6`; gates `manifest.valid`/`token.unique` (`AIOA-thesis/AGENTS.md:120-121`) |
| Operações | Tabela operação→rota: `OperationId` nomeado por verbo, `METHOD`, `PATH`, `AUTH`, `Params`, `Body`, `Output`; quem é dono da lista e onde fica o conjunto fechado (≤ 8 entradas) | `README.md:9`, `MODULE.md:47-50`; `AIOA-thesis/SKILL.md:246` |
| Portas/costuras | Três costuras padrão: relógio/id (para ETag e validade), integração intermodular (registry/autorização), uma adicional candidata = política de cache/headers (`swap|fake|failure`, dono, gatilho, ADR) | `MODULE.md:28-42`; `AIOA-thesis/AGENTS.md:70` |
| Dados e jurisdição | Router não tem tabelas (`MODULE.md:10-12`); `CacheKey`, `ETag`, `Vary` e `ResponsePolicy` são derivados — quem declara `public.cache` no módulo consumidor e quem é a verdade da validade; valor de cookie nunca vem do request | `MODULE.md:50`, `MODULE.md:31-33`; `AIOA-thesis/AGENTS.md:40` |
| Populações e exclusão | Quem fica de fora: cliente sem JavaScript (SSR e links tipados), leitor de tela (texto do link), proxy que remove headers, cliente sem suporte a requisição condicional, usuário de cache compartilhado; a resposta altera `SemanticNode`, `operations` e gerador | `AIOA-thesis/AGENTS.md:22`, `AIOA-thesis/SKILL.md:6`, `AIOA-thesis/SKILL.md:188` |
| Meios de uso | Como `link::<R>()` é consumido por HTML/template/CLI/voz; erros de rota e estados das operações nas projeções `semantic`/`json`/`summary`/`trace`/`visual`/`voice`/`cli` | `README.md:25`; `AIOA-thesis/SKILL.md:166-189` |
| Fronteira de confiança | Parâmetro de path é string do request até `TypedPath` + newtype validar; `If-None-Match`, `Accept` e headers são dados; adaptador deriva CSP/Referrer-Policy/X-Content-Type-Options/frame-ancestors e cookies `__Host-`; destino autoriza por requisição, não ordem de middleware | `MODULE.md:19-42`; `README.md:9-11`; `AIOA-thesis/AGENTS.md:40-41`, `AIOA-thesis/AGENTS.md:156-160` |
| Bibliotecas upstream | Versões/hashes de `axum`, `matchit`, `axum-extra::TypedPath` e `trybuild`; precedência static vs dinâmico, rejeição de captura, formato de erro de compilação; nenhum roteador/parser próprio | `README.md:5`, `MODULE.md:37-39`; `AIOA-thesis/AGENTS.md:159` |
| Orçamentos | Arquivos abertos, bytes de `ctx --brief`, tempo de `ctx`/`verify`, número de costuras e de entradas em `operations` | `AIOA-thesis/SKILL.md:241-248` |

## 3) O que precisa ser INVESTIGADO

Experimentos planejados; **nenhum resultado é afirmado**. Registrar `git_sha`, versões pinned, comando e população antes/depois.

| Experimento | Comando / protocolo | Fonte primária | Evidência a registrar (antes → depois) |
|---|---|---|---|
| Operação → rota e conflito global | Teste de mount com rota estática e dinâmica colidindo; `cargo nextest run -E 'package(router-auy)' -- route_conflict` | `README.md:5`; `MODULE.md:37-39` | Quem vence a colisão, erro emitido e se a decisão mudou `RouteSpec`/registry |
| `TypedPath` e newtypes | Casos `trybuild`: `Path<String>`, captura órfã, verbo errado, troca de newtypes; `cargo test -p router-auy --test trybuild` e `cargo nextest run -E 'package(router-auy)'` | `README.md:5`, `README.md:32`; `MODULE.md:19-21` | Quais programas compile-fail falham como esperado; normalizar stderr para não conter caminho absoluto (`AIOA-thesis/AGENTS.md:43`) |
| Links tipados | Renomear `PATH` de uma `RouteSpec` em teste; `rg -n 'https?://\|javascript:'` sobre a árvore antes/depois | `MODULE.md:25-27`, `README.md:25` | Onde o compilador falha; quantas strings de URL sobrevivem |
| Headers canônicos | Capturar cabeçalhos de uma resposta de teste e comparar com golden; checar `Content-Security-Policy`, `Referrer-Policy`, `X-Content-Type-Options`, `frame-ancestors` e ordem | `MODULE.md:28-30`, `README.md:30` | Ordem observada e diff no golden; quem escolhe cada valor |
| Cookies `__Host-` | Teste de atributos (`Secure`, `Path=/`, sem `Domain`, `HttpOnly`, `SameSite`) e redirect cross-site com auth-auy; valor injetado pelo request deve ser descartado | `MODULE.md:31-33`, `README.md:30` | Atributos emitidos, aceite do navegador, valor final escolhido pelo root |
| `304`/`ETag`/`Vary`/`CacheKey` antes do caso de uso | Instrumentar contador de chamadas do caso de uso; enviar `If-None-Match` e `HEAD`; `cargo nextest run -E 'package(router-auy)' -- cache.conditional_skips_use_case` | `MODULE.md:40-42`, `MODULE.md:50`, `README.md:30` | Chamadas ao caso de uso/banco antes e depois; `Vary` emitido; ETag fresco vs obsoleto |
| Registry fechado | Chamar operação desconhecida; observar `unmatched.operation` com opções válidas e nenhuma ação padrão | `MODULE.md:22-24`; `AIOA-thesis/AGENTS.md:157`, `AIOA-thesis/SKILL.md:154` | Código de saída, `hint`, lista de operações e ausência de fallback |
| Orçamento e gates | `cargo run -p auy -- ctx module=route --brief | wc -c`; `/usr/bin/time -f '%e' cargo run -p auy -- verify module=route --strict` (duas vezes); `./run.sh measure`; remover gates tocados isoladamente | `AIOA-thesis/AGENTS.md:174-179`, `AIOA-thesis/SKILL.md:225` | bytes, segundos, mesmo `golden_sha256`, e o que muda sem cada gate |

Fixar versões por hash/commit antes de publicar medição (`AIOA-thesis/AGENTS.md:159`); `medicoes.jsonl` não mede tokens nem decisões corretas (`AIOA-thesis/AGENTS.md:179`).

## 4) O que precisa ser DECIDIDO

IDs são reservas; ADR entra no mesmo diff da implementação (`AIOA-thesis/SKILL.md:227-239`).

| Decisão | Opções | Recomendação (rascunho) | Dono | Gatilho observável | ID da ADR |
|---|---|---|---|---|---|
| Fonte da operação → rota | `RouteSpec::PATH/METHOD` + registry; tabela externa; macro/DSL próprio | `RouteSpec` como única verdade; registry gerado e verificado, sem DSL | auy-router | `route.no_path_compiler` falha ou segundo roteador aparece | `ADR-router-001` |
| Dono do registry | Router owns; módulos consumidores publicam conjunto fechado | Consumidor publica, router valida; fora dele `unmatched.operation` | auy-router + donos dos módulos | Operação nova sem dono; `dispatch.fail_loud` falha | `ADR-router-002` |
| Newtypes e validação | `TryFrom<RawParams>` no contrato; validação no adaptador antes do caso de uso | Newtype no contrato; conversão e validação no adaptador, antes do efeito | auy-router | `boundary.input_before_use_case` falha | `ADR-router-003` |
| API de link | `link::<R>(&params) -> Uri`; string formatada; tipo opaco | `link::<R>()` tipado e fechado | auy-router | String de URL aparece em UI; `link.renamed_route_breaks_compile` falha | `ADR-router-004` |
| Origem da política de headers | Router canônico; handler escolhe; config do consumidor | Router deriva ordem canônica no adaptador; handler não escolhe | auy-router | `headers.canonical_order` falha | `ADR-router-005` |
| Forma do CSP/frame-ancestors | String livre; estrutura tipada com golden | Estrutura tipada no adaptador, golden com ordem estável | auy-router | Novo diretiva sem projetor/golden | `ADR-router-006` |
| Estratégia de cookie | `__Host-` only; `__Secure-` fallback; cookie do request | `__Host-`, `Secure`, `Path=/`, sem `Domain`, valor do root | auy-router + auy-auth | Redirect cross-site quebra; `cookie.scoped_by_root` falha | `ADR-router-007` |
| Quem produz `ETag`/`CacheKey` | Consumidor declara `public.cache`; router gera hash da resposta; ambos | Consumidor declara validade; router deriva `CacheKey`/`Vary`, sem renderizar | auy-router + consumidor | `cache.conditional_skips_use_case` falha | `ADR-router-008` |
| Onde resolver `304`/`HEAD` | Middleware global; adaptador antes do caso de uso; handler | Adaptador antes do caso de uso; nenhum banco/render | auy-router | Contador de caso de uso incrementa em `304` | `ADR-router-009` |
| Tipo de teste para erro de tipo | `trybuild`; teste runtime; ambos | Ambos: compile-fail para tipo/verbo, runtime para headers/cache | auy-router | Compila programa inválido; stderr muda entre versões | `ADR-router-010` |
| Costuras e `read_first` | Três atuais; cache como quarta; fixtures em `tests/` | Manter três (cache como política, não porta); fixtures dentro de `mount.test` | auy-router | Sexto arquivo aberto ou > 12.288 bytes | `ADR-router-011` |
| Gate novo de rota | Nenhum; gate de compile-fail; gate de cache | Nenhum até teste de remoção provar sinal/erro/população | auy-router | Falha não coberta pelos gates base | `ADR-router-012` |

## 5) Rascunho inicial do contrato

Sem implementação: forma proposta, não API publicada.

```rust
// contrato público — sem I/O, sem regra de negócio, sem Response própria
trait RouteSpec: sealed::Sealed {
    const PATH: &'static str;
    const METHOD: Method;
    const OP: OperationId;                     // registro fechado
    type Params: TypedPath + DeserializeOwned;  // newtypes, nunca String/HashMap
    type Body: DeserializeOwned;
    type Output: IntoResponse;
    const AUTH: AuthRequirement;               // Public | Authenticated(Level)
}
enum AuthRequirement { Public, Authenticated(AuthLevel) } // Level local → Assurance no root
trait RouteRegistry { fn resolve(op: OperationId) -> Result<RouteEntry, RouterError>; }
fn mount<R: RouteSpec, H>(router: Router, handler: H) -> Router;
fn link<R: RouteSpec>(params: &R::Params) -> Uri;
struct ResponsePolicy { headers: HeaderSet, cookie: CookiePolicy, cache: CachePolicy }
struct CacheKey { /* OperationId + Params + declaração public.cache do consumidor */ }
struct Vary(Vec<HeaderName>);                   // ordem canônica
fn resolve_conditional(req: &Request, cache: &CachePolicy, ports: &RoutePorts)
    -> Result<Conditional, RouterError>;        // 304/HEAD antes do caso de uso
struct RoutePorts { clock: Clock, ids: IdGen, /* integração intermodular */ }
```

**Invariantes propostas** (viram `invariants[]` com teste nomeado): `route.typed.params` → `ui.path_string_rejected`; `route.registry.closed` → `dispatch.unknown_operation_fails_loud`; `route.link.typed` → `link.renamed_route_breaks_compile`; `route.headers.canonical` → `headers.canonical_order`; `route.cookie.scoped` → `cookie.scoped_by_root`; `route.validation.before_effect` → `boundary.input_before_use_case`; `route.no_path_compiler` → `boundary.imports`; `route.conditional.before_use_case` → `cache.conditional_skips_use_case`. Contrato não depende de adaptador, HTML ou contrato de outro módulo (`AIOA-thesis/SKILL.md:99-117`).

**Envelope de erro** (`AIOA-thesis/AGENTS.md:38`, `AIOA-thesis/SKILL.md:137-155`):

```json
{"code":"unmatched.operation","message":"Operação desconhecida.","reproduce":"cargo run -p auy -- run op=issue_invoice","hint":"Operações válidas: list_orders, show_order, cancel_order","retryable":false}
```

Outros códigos reservados: `route.invalid_params` (`2`), `route.policy.mismatch` (`4`), `route.capture.orphan` (`8`). `stdout` é dado; `stderr` é log; valor inválido devolve opções, nunca ação padrão (`AIOA-thesis/SKILL.md:154`).

**Golden proposto** — `golden/route/mount.json`: PATH/METHOD por operação, URI gerada por `link`, ordem canônica dos headers, atributos de cookie e decisão `304`/`200`, sem caminho absoluto, URL livre ou valor sensível; sidecar com as oito chaves em ordem fixa. Gerado por `repo gen`; `repo gen --check` compara bytes; nunca editado à mão (`AIOA-thesis/AGENTS.md:166-170`).

**Trybuild** — fixtures de compile-fail para captura órfã, verbo errado, `Path<String>` e troca de newtypes; saída normalizada antes de virar golden, porque stderr pode conter caminho absoluto (`AIOA-thesis/AGENTS.md:43`).

## 6) Prova

Comandos a executar; **nenhum está verde hoje**.

| O que provar | Comando | Critério |
|---|---|---|
| Testes colocalizados e compile-fail | `cargo nextest run -E 'package(router-auy)'` e `cargo test -p router-auy --test trybuild` | Nomes comportamentais, segundos, base vermelha corrigida antes da nova regra (`AIOA-thesis/AGENTS.md:76-81`) |
| Gate único de pronto | `cargo run -p auy -- verify module=route --strict` duas vezes seguidas | Verde nas duas, mesmo golden, relatório acumulado, ordem fixa de gates, < 60 s (`AIOA-thesis/AGENTS.md:36`, `AIOA-thesis/AGENTS.md:83`) |
| Orçamento de contexto | `cargo run -p auy -- ctx module=route --brief | wc -c` e contagem de arquivos abertos | ≤ 12.288 bytes, ≤ 5 arquivos, termina em `repo verify module=route` (`AIOA-thesis/AGENTS.md:15`, `AIOA-thesis/AGENTS.md:175`) |
| Golden e trybuild determinísticos | `repo gen --check`; comparar `golden_sha256` entre execuções; normalizar stderr | Byte-idêntico; sem caminho absoluto/URL escolhida pelo chamador; sidecar com 8 chaves (`AIOA-thesis/AGENTS.md:166-179`) |
| Teste de remoção de gate | Desligar cada gate tocado isoladamente, inclusive qualquer gate novo de cache/compile-fail | Se nada muda em diff/erro/custo, remover gate (`AIOA-thesis/AGENTS.md:37`, `AIOA-thesis/AGENTS.md:86`, `AIOA-thesis/SKILL.md:225`) |
| ADR no diff | `git diff --name-only` no mesmo commit da mudança | Toda ADR disparada na seção 4 está no diff; `verify.only_gate` (`AIOA-thesis/SKILL.md:227-239`) |
| Medição real | `./run.sh measure` e `cd tese/exemplos && ./medir.sh` | Proveniência: instrumento, `git_sha`, população; sem publicar tokens/decisões a partir de `medicoes.jsonl` (`AIOA-thesis/AGENTS.md:179`, `AIOA-thesis/SKILL.md:256-275`) |

## 7) Limites honestos

- Não há código, teste, golden ou medição neste diretório; tudo aqui é hipótese até execução.
- A tese prova **forma**, não correção de domínio, resistência a ataque real nem uso por todas as populações (`AIOA-thesis/SKILL.md:6`, `AIOA-thesis/AGENTS.md:193-195`). CSP, `SameSite` e `Vary` corretos não são provados por gate verde.
- Comportamento de `axum`/`matchit`/`TypedPath` (precedência de rotas, rejeição de captura) depende da versão fixada e precisa de teste, não de suposição; mensagens de `trybuild` variam entre versões de compilador (`AIOA-thesis/AGENTS.md:159`).
- Contador de caso de uso em teste local não prova cache hit rate, correção de ETag em produção nem ausência de efeito em proxy intermediário.
- Links tipados provam ausência de string livre no código; não provam que o texto do link é compreensível por leitor de tela. Amostragem com NVDA/VoiceOver/TalkBack, teclado alternativo, ampliador e pessoas reais continua necessária (`AIOA-thesis/SKILL.md:188-189`).
- Autoridade continua no destino por requisição: registry fechado e `AuthRequirement` não concedem permissão (`AIOA-thesis/AGENTS.md:40`, `AIOA-thesis/AGENTS.md:158`).
- Sem protocolo `agent-measure/1` com contador de tokens e verificador externo, nada aqui afirma custo em tokens ou decisões corretas (`AIOA-thesis/AGENTS.md:179`).

## 8) Próximo comando e definição de pronto

**Próximo comando:** `cargo run -p auy -- ctx module=route --brief` (espera-se falhar: os quatro arquivos de `read_first` não existem). Corrigir a base antes de mudar comportamento (`AIOA-thesis/AGENTS.md:77`), escrever primeiro o teste vermelho `dispatch.unknown_operation_fails_loud`, decidir `ADR-router-001` e `ADR-router-008` no mesmo diff, e só depois implementar o mínimo.

**Definição de pronto:** agente sem memória responde as oito perguntas em até cinco arquivos; `cargo run -p auy -- verify module=route --strict` verde duas vezes seguidas com o mesmo golden; cada camada tocada respondeu quem fica de fora e isso alterou contrato e gerador; toda fronteira de porta/evento/tabela/comando consequente está em `invariants[]` ou ADR no diff; nenhuma ferramenta aberta no registro de funções; `secrets.absent` passa com CLI e golden; índice e golden gerados; medição publicada vem de execução real com proveniência (`AIOA-thesis/AGENTS.md:184-193`, `AIOA-thesis/SKILL.md:276-293`).
