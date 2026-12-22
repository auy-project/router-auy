# router-auy — defesa e desempenho

**Status: rascunho histórico, não é contrato nem resultado medido.** Documento da era `0.1.0`; a árvore atual é `0.4.0` e o medido vigente está em [`../evidence/README.md`](../evidence/README.md). O que abaixo depende de execução continua não medido neste texto. Este documento registra intenção de defesa, divisão de responsabilidade e prova a escrever — não conformidade, não selo de segurança, não medição de desempenho. Norma: `AIOA-thesis/AGENTS.md:15-45`, `AGENTS.md:115-128`, `AGENTS.md:156-162`, `AGENTS.md:182-195`; `AIOA-thesis/SKILL.md:14-25`, `SKILL.md:198-199`, `SKILL.md:213-225`. Plano de adesão: [`00-plano-aioa.md`](00-plano-aioa.md).

## 1) Ameaças e superfícies

- **Invasão por dado de request virando estrutura:** query string e URL de `GET`, parâmetro de path, corpo de formulário, `If-None-Match`, `Accept` e demais headers são dados até o adaptador validar (`AGENTS.md:156-160`). Riscos concretos: parâmetro escolhendo destino (open redirect), `javascript:`/`data:` em link, captura órfã, verbo errado, injeção de CRLF em header, cookie forjado pelo request, mass assignment, corpo sem limite, SSRF por URL livre, operação desconhecida caindo em ação padrão e envenenamento de cache por `ETag`/`Vary`.
- **Infecção por linguagem externa:** texto de query, formulário, link, descritor de ferramenta ou mensagem de par tentando virar rota, operação, URL, header, template ou comando. Toda linguagem é dado; não existe ferramenta aberta, URL livre, caminho livre, credencial ou destino escolhidos pelo chamador (`AGENTS.md:39`, `AGENTS.md:156`). Não há DSL de path, parser próprio, `Response` próprio ou `IntoResponse` paralelo: `axum`/`matchit` e `TypedPath` são a única verdade (`MODULE.md:37-39`).
- **Poisoning de fronteira:** input não declarado chegando ao caso de uso; valor de cookie do request sendo reemitido; header do cliente alterando ordem canônica; `Vary` aberto por header arbitrário; `CacheKey` com timestamp/id aleatório; redirect composto por concatenação de string. A validação acontece no adaptador **antes** do caso de uso e campos não declarados são descartados (`MODULE.md:40-42`).
- **Superfícies a cobrir:** query string e GET URL (incluindo link interno gerado), formulário (CSRF e mass assignment), headers canônicos, cookies `__Host-`, envio de requisição ao destino (registry fechado), cache condicional `304`/`ETag`/`CacheKey`/`Vary`, backpressure/rate-limit e prova de compilação `trybuild`.
- **Resiliência/desempenho a provar, não a afirmar:** `If-None-Match`/`HEAD` resolvidos antes do caso de uso evitam banco e render no caminho `304`; limites de corpo e concorrência são declarados, não improvisados; backpressure e rate-limit vivem no adaptador com política declarada; erros são estruturados e `stdout` é dado, `stderr` é log; orçamentos `ctx` < 1 s, `verify --strict` < 60 s, ≤ 5 arquivos, `ctx --brief` ≤ 12.288 bytes (`AGENTS.md:174-179`). Nenhum ganho de cache hit rate, latência ou custo é afirmado sem medição real.

## 2) Invariantes já possuídos (citando `MODULE.md`)

"Possuídos" significa **declarados no manifesto** (`MODULE.md:22-42`); são a dívida de prova do crate, não testes executados. Os nomes de teste são os contratos de prova a escrever.

| Invariante (`MODULE.md`) | Regra | Teste nomeado no manifesto |
|---|---|---|
| `route.typed.params` | Nenhum handler público recebe `Path<String>` ou `HashMap`; capturas são newtypes validados | `ui.path_string_rejected` |
| `route.registry.closed` | Operação fora do registro falha com `unmatched.operation` e lista de opções, nunca ação padrão | `dispatch.unknown_operation_fails_loud` |
| `route.link.typed` | Todo link interno nasce de `RouteSpec`; nenhuma string de URL no código de UI | `link.renamed_route_breaks_compile` |
| `route.headers.canonical` | CSP, Referrer-Policy, X-Content-Type-Options e frame-ancestors derivados no adaptador, não escolhidos no handler | `headers.canonical_order` |
| `route.cookie.scoped` | Cookies com `__Host-`, `HttpOnly`, `Secure`, `SameSite`; valor e destino nunca escolhidos pelo chamador | `cookie.scoped_by_root` |
| `route.validation.before_effect` | Input validado no adaptador antes do caso de uso; campos não declarados descartados | `boundary.input_before_use_case` |
| `route.no_runtime_path_compiler` | Sem roteador ou parser em runtime: `:id` é traduzido em macro para o literal `{id}`; axum, matchit e `PathParams::to_uri()` são a única verdade | `boundary.imports` |
| `route.conditional.before_use_case` | `If-None-Match` e `HEAD` resolvidos antes do caso de uso; `304` não toca banco nem renderiza | `cache.conditional_skips_use_case` |

`MODULE.md` é o único lugar com front matter (`AGENTS.md:33`). Nenhum campo `a11y.*` ou `security.*` entra em contrato, golden ou `ctx` (`AGENTS.md:41`); a defesa vive nos invariantes e no comportamento do adaptador, não em metadado de segurança.

## 3) Divisão framework / adaptador vs crate

| Camada | Possui | Não possui | Valida / autoriza |
|---|---|---|---|
| **Crate `router-auy` (contrato e caso de uso puro)** | `RouteSpec` selado, `RouteRegistry`, `LinkBuilder`, `ResponsePolicy`, `OperationId` fechado, `CacheKey`, `Vary` de conjunto fechado, decisão `Conditional`, envelope de erro e nomes de teste | I/O, HTTP concreto, HTML/CSS, banco, regra de negócio, `Response`/`IntoResponse` próprios, roteador/parser/DSL próprios, autorização global, dependência de `auy`, `auth-auy`, `template-auy` ou de outro contrato | Nomeia operação, rota, política e forma do erro; não autoriza e não escolhe destino a partir de parâmetro (`AGENTS.md:40`) |
| **Adaptador axum (I/O injetada no root)** | `TypedPath` + newtypes, `Input` validado antes do caso de uso, CSRF por requisição, limite de corpo, headers e cookies canônicos, registry fechado, resolução condicional `304`/`HEAD`, backpressure/rate-limit com política declarada | Regras de domínio, string de URL no handler, cookie escolhido pelo request, header cru do cliente, fallback de operação | Valida captura e corpo, descarta campos não declarados, deriva `CacheKey`/`Vary`/headers/cookies e falha com `unmatched.operation` quando a operação não existe |
| **Framework / composition root** | Composição das concretizações, declaração de `public.cache` e de limites pelo módulo consumidor, identidade vinda de `auth-auy`, projeção `SemanticNode`, orçamento de contexto e tempo | Rota inventada por concatenação, autorização por ordem de middleware, ferramenta aberta, URL livre, valor de cookie do request | Liga a operação ao destino autorizado; a política é declarada, não negociada por requisição |
| **Destino da requisição** | Autoridade sobre o recurso chamado | Confiança cega em registry, em `AuthRequirement` ou em ordem de middleware | Autoriza por requisição, com menor privilégio (`AGENTS.md:158`) |

Fronteira de confiança: parâmetro, corpo, cookie e header são **dados** até o adaptador validar; o destino é escolhido pelo registry/root, nunca pelo request. Link interno nasce de `RouteSpec`; nenhuma URL absoluta, `javascript:` ou `data:` entra em atributo de navegação. Nenhuma ferramenta aberta, caminho livre, credencial livre ou destino livre é exposto ao chamador (`MODULE.md:43-50`, `README.md:8-11`).

## 4) Superfície → mecanismo → prova

Todas as provas abaixo são **propostas**; nenhuma foi executada. Os nomes em `MODULE.md` são os contratos de teste a implementar.

| Superfície | Ameaça | Mecanismo (dono) | Prova proposta |
|---|---|---|---|
| Query string e GET URL | `?redirect=`, `?next=`, parâmetro escolhendo destino; esquema `javascript:`/`data:`; captura órfã; `Path<String>`/`HashMap` | `TypedPath` + newtypes no adaptador; parâmetro nunca é destino; `link::<R>(&params)` é a única origem de URI interna; esquema relativo ou `http(s)` de conjunto fechado, qualquer outro recusado com `route.invalid_params`; nenhuma concatenação de URL | `ui.path_string_rejected`; `link.renamed_route_breaks_compile`; `trybuild` para `Path<String>` e captura órfã; teste com `javascript:`/`data:` e com `redirect=` externo |
| Redirect / open redirect | Valor do request virando Location absoluto; destino de outro origin | Destino vem de `RouteSpec`/registry e da política do root; request pode nomear chave de um conjunto fechado, nunca URL; fora do conjunto, `unmatched.operation`/`route.invalid_params` com opções válidas | `dispatch.unknown_operation_fails_loud`; teste de callback/redirect com URL externa recusada e `hint` sem eco do valor |
| Formulário e mass assignment | Campo não declarado alterando estado; corpo grande; CSRF cross-site | `Input` tipado validado no adaptador antes do caso de uso; campos não declarados descartados; CSRF por requisição, ligado à sessão e verificado antes de qualquer efeito; limites de `Content-Length` e teto de stream | `boundary.input_before_use_case` (`route.validation.before_effect`); teste com campo extra e com token CSRF ausente/trocado; limite de corpo devolvendo erro estruturado |
| Headers canônicos | Injeção CRLF, handler escolhendo CSP, `Vary` aberto, ordem instável | CSP, `Referrer-Policy`, `X-Content-Type-Options` e `frame-ancestors` derivados no adaptador a partir de estrutura tipada; `Vary` é conjunto fechado em ordem canônica; **sem CRLF porque valores são tipados** (`HeaderName`/`HeaderValue`), nunca string crua do request; nenhum valor escolhido pelo chamador | `headers.canonical_order`; golden `golden/route/mount.json` com ordem estável; teste com valor contendo `\r\n` recusado na conversão tipada |
| Cookies | Cookie do request reemitido, `Domain` amplo, falta de `Secure`/`HttpOnly`, `SameSite` errado no cross-site | `__Host-`, `HttpOnly`, `Secure`, `Path=/`, sem `Domain`, `SameSite` definido no adaptador; valor e destino vêm do root/`ResponsePolicy`; cookie recebido é descartado, nunca confiado | `cookie.scoped_by_root`; teste de atributos emitidos e de valor injetado pelo request; homologação manual com navegador (ainda não feita) |
| Envio de requisição ao destino | Operação desconhecida caindo em fallback; ferramenta aberta; SSRF por URL livre; destino escolhido pelo chamador | `RouteRegistry` fechado com `OperationId`; fora dele, `unmatched.operation` + opções válidas; nenhuma ferramenta de rede irrestrita e nenhuma URL livre no registro de funções; destino vem do registry/root | `dispatch.unknown_operation_fails_loud` (`route.registry.closed`); inspeção do registro de funções; `boundary.imports` |
| Cache `304`/`ETag`/`CacheKey`/`Vary` | `If-None-Match` forjado; ETag instável; `Vary` por header arbitrário; render/banco em `304` | Adaptador resolve `If-None-Match` e `HEAD` **antes** do caso de uso; `ETag`/`CacheKey` derivadas de `OperationId` + `Params` tipados + `public.cache` declarado; `Vary` fechado; `304` sem banco e sem render; sem timestamp gerado ou id aleatório em golden | `cache.conditional_skips_use_case` com contador de chamada ao caso de uso; `repo gen --check` com `golden_sha256` estável; `determinism.injected` |
| Backpressure / rate-limit | Flood de requisições, corpo ilimitado, fila sem teto, `429` improvisado | Política declarada no manifesto do módulo consumidor e aplicada no adaptador: teto de corpo, concorrência e taxa por `OperationId`; excesso devolve erro estruturado com `Retry-After` tipado e `retryable:true`; nenhuma ação padrão e nenhum limite escolhido pelo request | Teste colocalizado com política declarada e contador de rejeições; gate candidato da seção 5 permanece inativo até teste de remoção |
| `trybuild` (prova de compilação) | Programa com captura órfã, verbo errado, `Path<String>` ou troca de newtypes compilar | Fixtures compile-fail no adaptador; stderr normalizado para não conter caminho absoluto ou versão de compilador em golden | `cargo test -p router-auy --test trybuild`; `ui.path_string_rejected`; `link.renamed_route_breaks_compile` |
| Erro, orçamento e resiliência | Erro sem `reproduce`, dica com valor sensível, `stdout` poluído, contexto estourado | `code`/`message`/`reproduce`/`hint?`/`retryable?`; `stdout` é dado, `stderr` é log; códigos reservados `route.invalid_params`, `route.policy.mismatch`, `route.capture.orphan`; ≤ 5 arquivos, `ctx --brief` ≤ 12.288 bytes, `ctx` < 1 s, `verify --strict` < 60 s | `errors.structured`, `dispatch.fail_loud`, `commands.live`; `cargo run -p auy -- ctx module=route --brief \| wc -c`; duas execuções de `verify module=route --strict` |

## 5) Gates — nenhum específico ativo

Nenhum gate específico deste crate entra em `verify` por padrão. Valem os gates base do catálogo AIOA e os condicionais já declarados. Um rótulo novo só vira gate se o sinal **não** estiver coberto pelos testes da §4, com linha de base, ADR ligada ao diff e teste de remoção; se desligá-lo não muda diff, erro ou custo, ele sai. Regra canônica registrada em `docs/implementation/02-validacao.md` neste workspace.

## 6) Limites honestos

- Não há código, teste, golden, `trybuild`, medição nem homologação neste diretório; mecanismos e provas acima são hipóteses até execução.
- A tese prova **forma**, não correção de domínio, resistência a ataque real, uso real por todas as populações ou desempenho (`SKILL.md:14`, `AGENTS.md:193-195`). CSP, `SameSite` e `Vary` corretos não são provados por gate verde.
- Comportamento de `axum`/`matchit`/`TypedPath` (precedência de rotas, rejeição de captura) depende da versão fixada; mensagens de `trybuild` variam entre compiladores. Fixar versões por hash/commit antes de publicar qualquer medição (`AGENTS.md:159`).
- Um contador de caso de uso em teste local não prova cache hit rate em produção, correção de `ETag` sob carga nem ausência de efeito em proxy intermediário.
- Links tipados provam a ausência de string livre no código; não provam que o texto do link é compreensível por leitor de tela. Amostragem com NVDA/VoiceOver/TalkBack, teclado alternativo, ampliador e pessoas reais continua necessária (`SKILL.md:188-189`).
- Registry fechado e `AuthRequirement` **não** concedem permissão: autoridade permanece no destino por requisição; não existe autorização global por ordem de middleware (`AGENTS.md:40`, `AGENTS.md:158`).
- `Vary` fechado e headers tipados reduzem a superfície de injeção por construção; não provam que proxies, navegadores ou CDNs aplicarão a política como esperado.
- Política de rate-limit/backpressure declarada no adaptador não é garantia de disponibilidade sob ataque; limites e custos precisam de medição com população nomeada.
- `manifestsHash` prova frescor do índice, não integridade adversária; nenhuma medição publicada daqui vem de `medicoes.jsonl` como razão de tokens por decisão correta (`AGENTS.md:179`).

## 7) Próximo comando

```bash
# Base primeiro: espera-se falhar, porque read_first nomeia arquivos inexistentes.
cargo run -p auy -- ctx module=route --brief

# Depois, na ordem: teste vermelho, fixtures, ADRs no mesmo diff, implementação mínima.
cargo nextest run -E 'package(router-auy)' -- dispatch.unknown_operation_fails_loud
cargo test -p router-auy --test trybuild
cargo run -p auy -- verify module=route --strict   # duas vezes seguidas, mesmo golden
```

Escrever `dispatch.unknown_operation_fails_loud` antes de qualquer implementação; decidir `ADR-router-001` (fonte da operação), `ADR-router-004` (API de link), `ADR-router-007` (cookie), `ADR-router-008` (`ETag`/`CacheKey`) e `ADR-router-010` (compile-fail) no mesmo diff que mudar contrato ou abrir costura (`SKILL.md:227-239`). Nenhum gate da seção 5 é ativado sem teste de remoção e linha de base registrados no diff.
