# Integração com `html-auy`, `css-auy` e `template-auy`

> Norma: [`../../MODULE.md`](../../MODULE.md) e `AIOA-thesis/`. Este documento fixa **quem é dono
> de cada tipo** e **qual ponte falta**, para que a integração não vire dependência cruzada entre
> contratos. Nenhum crate de contrato importa outro: a ponte mora no composition root.

## 1. Regra de propriedade

| Camada | Dono | O que pode fazer |
|---|---|---|
| `router-auy` | operação, path, método, autoridade por requisição, validador de cache, CSP padrão, cookie | validar e derivar; não conhece HTML, CSS nem template |
| `html-auy` | markup, semântica, formulário, tool form | emitir bytes escapados; não escolhe header nem destino |
| `css-auy` | folha tipada e hash determinístico | emitir CSS canônico; não abre navegador |
| `template-auy` | view compilada, partial, metadados de operação/asset/cache/CSP | descrever a representação; não transporta nem autoriza |
| composition root | conversões entre os modelos acima | é a única camada que vê todos |

## 2. Matriz dos pontos aprovados

| # | Tema | No router | No stack vizinho | Estado da ponte | Próximo passo concreto |
|---|---|---|---|---|---|
| 1 | CSRF de formulário | `CsrfConfig` valida cookie `__Host-csrf` + header `x-csrf-token` **ou** campo `_csrf` (configurável por `with_field`) em urlencoded/multipart; corpo restaurado ao handler | `html_auy::CsrfToken` emite `<input name="_token">` | **porta feita no router**; o root alinha `with_field("_token")`/`with_names` e declara o cookie via `COOKIE`/`COOKIES` | `auth-auy`/template emitem o mesmo nome de campo e o cookie declarado; cookie CSRF continua `__Host-csrf` |
| 2 | CSP | `Csp` tipada (`contract.rs`), default `STRICT`, `frame-ancestors` de `OriginPolicy` | `template_auy::CspPlan`/`CspSource` com fontes dinâmicas | modelos paralelos; `Csp` é `&'static`, `CspPlan` é `Vec` | decidir o dono: ou router aceita CSP do handler (valida e acrescenta `frame-ancestors`), ou template projeta em tabela estática |
| 3 | Nonce | gerado por `NonceSource`, entregue ao handler por `CspNonce` e usado no header | `html-auy` emite atributo `nonce` quando recebe o valor | **feito no router**; falta o template consumir `CspNonce` | template passa `nonce` ao `Markup`/script; teste de que o nonce do markup é o do header |
| 4 | CachePlan | Construtores fechados: `PRIVATE`, `NO_STORE`, `public(≤86400s)`, `versioned`/`asset` com `AssetVersion` gerado pelo router | `template_auy::CachePlan { class, etag: Sha256, vary, csp }` | modelos paralelos; a macro não emite cache longo | projeção no root: `class → visibility/max_age`, `etag → validator do handler`, `vary → VARY`, `csp → Csp`; assets versionados saem de `Asset::versioned_url()` |
| 5 | ETag | validador de rota por URL (operação + versão + hash do URI), só em `Public` | `template_auy::Sha256` do HTML canônico | router não aceita ETag do handler sem `HANDLER_CACHE` (que desliga cache-control) | separar `HANDLER_ETAG` de `HANDLER_CACHE`: handler fornece validador e router mantém o resto |
| 6 | Link → `LUrl`/`Action` | `link<R>(&params) -> Result<Uri, RouteError>` | `html_auy::LUrl::new(&str)`, `Action::new(LUrl)`, `template_auy::Action` | `Uri` não entra em `LUrl` sem `to_string()` e um `Option` | ponte tipada: `link` também devolve um caminho validado que `LUrl` aceite, ou `html-auy` ganha `LUrl::from_path(&Uri)` |
| 7 | Método de formulário | `RouteSpec::METHOD` registra o verbo de fio; `FORM_METHOD` declara os métodos aceitos via `_method` | `html_auy::Method` com `_method` para PUT/PATCH/DELETE | **porta feita no router**: `_method` de `urlencoded`/`multipart` troca o método semântico antes de origem/CSRF, só na allowlist da rota | template e router concordam na allowlist; `GET`/`HEAD`/`OPTIONS` nunca são alcançáveis |
| 8 | Operação | `OperationId` fechado | `template_auy::Operation`, `OperationMeta { id, method, partial }` | id como `&str` de um lado, newtype do outro | root converte; `OperationMeta.id` passa a ser `OperationId` quando template depender do contrato |
| 9 | Eventos AG-UI | `AgentEvent { ToolProposed, ToolCompleted, InterruptRequested }` | `template_auy::AgentStreamEvent` | duas enums | uma enum canônica em `router-auy`; template reexporta ou projeta |
| 10 | Confirmação de efeito | `ConfirmationLedger` assíncrono (`decide_async`) + `EffectRequest` com `effect`, `grant` e headers; consequente só com ledger, `Pending` devolve 409 com diff nomeado e `Denied` é 403 | `ConfirmationRequest`/`ConfirmationResult`, `ServerFn` | **porta feita no router**; os tipos de UI, o vínculo do `grant` ao sujeito e a retomada idempotente são do root | root implementa o ledger ligando ao `ConfirmationId` do template, consulta `request.grant` e redige o diff |
| 11 | WebMCP | `WebMcpForm { action, method, name, description }`; formulários só para path sem captura | `html_auy::ToolForm` + `ToolId`/`ToolDescription` | descritores duplicados | uma projeção: router produz `ToolId`/descrição, html emite o `<form>` |
| 12 | Assets | `AssetSource`/`Asset`/`AssetKey` + `Routes::assets`: rota sem handler, `ETag` do hash, `Content-Length`, `Range` de uma faixa, 304/412, cache imutável só com `?v=` canônico, `nosniff` | `html_auy::AssetPlan/AssetPolicy/ResolvedAssets`, `template_auy::AssetKey/AssetPlan` | **porta feita no router**; falta o root converter `AssetPlan`/`AssetKey` em `AssetSource` | root implementa `AssetSource` sobre o `AssetPlan` do template (hash como `ETag`) e resolve CSS/JS do html com `Asset::versioned_url()` |

| 13 | Semântica | nenhuma projeção; o router só expõe metadados de operação | `html_auy::SemanticNode`, `tool_card`, `AgentLiveRegion`, `confirmation`; ponte de formulário em implementação no `html-auy` | ausente no router, **em implementação no html-auy** | root consome os nós do `html-auy` na projeção MCP/AG-UI; o router não duplica o tipo |
| 14 | CSS | `Csp` (style-src próprio + nonce) | `css-auy` folha canônica com hash | sem ligação | hash da folha vira ETag de asset; CSP cobre `style-src` do stack |

## 3. Ordem recomendada

1. **Nonce e CSP** (3, 2, 14): hoje o header e o markup não podem concordar; é o que quebra página renderizada.
2. **CSRF** (1): o formulário SSR não atravessa o adaptador sem isso.
3. **Link e método** (6, 7): são a fronteira de navegação do usuário.
4. **Cache/ETag** (4, 5, 12): exige separar validador de cache-control.
5. **Operação, evento e confirmação** (8, 9, 10): superfície de agente.
6. **Semântica** (13): fecha quem fica de fora.

## 4. O root: `auy` central

O composition root será o `auy` central (o mesmo CLI/ biblioteca do ecossistema), não um crate
novo por módulo. O plano detalhado vive no repositório `auy`
(`docs/design/05-root-e-pontes.md`); [`01-root-auy.md`](01-root-auy.md) só registra a fronteira.
Nenhuma conversão acima foi implementada no root.

## 5. Limites

- Nenhum ponto acima foi provado ponta a ponta: não existe composition root neste ambiente.
- `router-auy` não depende de nenhum dos três crates e não deve passar a depender; as conversões são do root.
- O que já está provado no router: nonce entregue ao handler (`CspNonce`), CSP tipada e validada,
  validador por URL, `Set-Cookie` fiscalizado, `link` validado, `max_events` e concorrência até o fim
  do corpo.

## 6. Gates de integração

- Conversões do root, golden e CLI: `not_run` (dono `auy-router`); próximo comando `./tools/verify.sh --strict`.
