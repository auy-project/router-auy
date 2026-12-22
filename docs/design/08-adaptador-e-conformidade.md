# router-auy — adaptador e conformidade

> **Status: rascunho de desenho, não é contrato.** Norma: `MODULE.md` e `../AIOA-thesis/`.
> Continua [`04-tres-frentes-e-fire-test.md`](04-tres-frentes-e-fire-test.md) e
> [`07-hardening-em-profundidade.md`](07-hardening-em-profundidade.md); não os substitui.
> Fontes da tese (fora do workspace): `AIOA-thesis/tese/07-confianca.md`,
> `23-seguranca-operacional.md`.
> Prova de consumo (fora do pacote): `fire-test/README.md`.

## 0. Veredito

O `router-auy` não se justifica por mecânica HTTP. `axum`, `matchit`, `TypedPath` e `tower` já
cobrem roteamento, extração e composição, e o projeto não deve reimplementar nenhum deles.

Ele se justifica se for o **adaptador verificável do contrato** da tese: a peça que faz
"contrato nomeia a operação, adaptador valida, sistema de destino autoriza por requisição" valer
para toda operação, em toda projeção, sem depender de o app lembrar. Se ele for só typed paths com
uma API mais agradável, um uso avançado de `axum` ganha.

A pergunta não é "router ou axum". É: **cada app reimplementa o contrato, ou o contrato é uma
biblioteca que falha no boot e no teste?**

## 1. As obrigações da tese no adaptador

| Obrigação (`07-confianca`, `23-seguranca-operacional`) | Como o adaptador cumpre | O que `axum` avançado não dá |
|---|---|---|
| Contrato nomeia a operação | `OperationId` no registry; `tool name = operation.id` | path + handler, sem conceito de operação |
| Registro fechado, nenhuma ferramenta aberta | `finish()` congela; desconhecido falha com `unmatched.operation` e opções válidas | `Router` é aberto; `merge` sempre acrescenta |
| Adaptador valida | `Input`, limites, origem e CSRF antes do caso de uso | extractors e middleware montados à mão |
| Destino autoriza por requisição | uma decisão por operação, via porta; sem autoridade ambiente | middleware global ou extractor ad hoc |
| Linguagem é dado | nenhum verbo, destino, URL ou credencial vem do texto | nada impede um handler de aceitar |
| Ferramenta mínima e efeito nomeado | `EffectClass`, `dry-run`, diff e confirmação | não existe |
| Orçamento declarado | tetos por operação e por stream | não existe |
| Erro que ensina | envelope canônico com `reproduce`, `hint` e opções | rejection padrão |
| Default seguro | boot recusa manifesto inseguro | aceita qualquer composição |
| Proveniência do que é servido | asset por manifesto com hash | `ServeDir` serve o disco |
| Redação antes da projeção | no pipeline de erro e telemetria | não existe |
| Uma operação, N projeções | HTTP, MCP, WebMCP e AG-UI | só HTTP |

Essa tabela é a justificação. O que falta ao `axum` não é roteamento: é **semântica de operação** e
**conformidade provável**.

## 2. Os cinco mecanismos

Em ordem de valor. Todos aplicam "derivados nunca são editados à mão" e "verificação é executável".

### 2.1 Superfície como artefato derivado

O registry dump (operações, métodos, paths, origens, efeitos, requisitos e orçamentos) é gerado por
`auy gen` e comparado por `gen --check`. Ninguém edita a lista de ferramentas à mão.

- **Por que a tese exige:** verdade mínima no contrato; derivado com hash e escritor único.
- **Prova:** `gen --check` byte-idêntico; operação nova muda o artefato no diff.
- **Benefício:** um arquivo canônico responde ao agente o que existe, o que cada operação exige e o
  que ela pode fazer, sem ler handlers.

### 2.2 Paridade entre projeções

Enumerar o registry e provar que HTTP, MCP, WebMCP e AG-UI aplicam a mesma validação, a mesma
decisão, o mesmo orçamento, o mesmo envelope de erro e a mesma confirmação de efeito.

- **Por que a tese exige:** uma operação, N projeções; nenhuma rota preferencial por ser "de IA".
- **Prova:** teste de propriedade sobre o registry; para cada operação, a matriz de projeções é
  completa ou declaradamente parcial.
- **Benefício:** "uma operação, N projeções" deixa de ser slogan e vira propriedade executável.

### 2.3 Kit de conformidade do adaptador

Suíte reutilizável das obrigações da §1: condicional antes do caso de uso, auth antes do work,
nenhuma ferramenta aberta, `Vary` fechado, redação, orçamento, efeito confirmado.

- **Por que a tese exige:** a forma é provada, não a implementação; o kit prova o adaptador sem
  depender deste crate.
- **Prova:** os mesmos casos rodam contra `router-auy` e contra qualquer adaptador `axum`.
- **Benefício:** se o kit passa em 200 linhas de `axum`, o router não se justifica; se não passa,
  a lacuna está nomeada.

### 2.4 Ledger de efeito e idempotência

`dry-run`, diff nomeado, confirmação e `confirmation_id` unificados entre HTTP e MCP; retomada
idempotente; nenhum efeito sem decisão e confirmação.

- **Por que a tese exige:** efeito consequente tem nome, revisão e retomada idempotente.
- **Prova:** `hitl.agent_cannot_self_confirm`, `hitl.resume_no_duplicate_effect`,
  `effect.dry_run_before_commit`.
- **Benefício:** é o que torna o agente utilizável, não só seguro.

### 2.5 Postura e diff de superfície

No boot, um relatório determinístico por origem: controles ligados, delegados ao edge, exceções
ativas e a decisão que as justifica. Adicionar rota muda um artefato revisável.

- **Por que a tese exige:** zero-instance; afrouxamento é decisão com dono, não configuração.
- **Prova:** manifesto inseguro não sobe; o diff mostra nova ferramenta, origem, efeito ou orçamento.
- **Benefício:** o revisor vê o que a mudança expôs, não só o que ela roteia.

## 3. Critério de justificação

Aplicar o teste de remoção da própria tese: **se desligar o router não muda diff, erro ou custo, ele
sai.**

| Dimensão | Com router | Sem router (axum avançado) | Como medir |
|---|---|---|---|
| Diff | superfície derivada aparece no review | revisão manual de handler por handler | contagem de linhas e de arquivos tocados por operação nova |
| Erro | envelope canônico, opções, boot que recusa | erro depende de cada handler e de cada middleware | casos hostis que falham vs passam |
| Custo | overhead declarado | baseline puro | `auy measure`, p50/p95/p99, alocações, runner e commit |

Se um módulo de ~200 linhas sobre `axum` entrega os mesmos três deltas, o router é embalagem e não
deve ser implementado.

## 4. O que não cabe

Reimplementar `hyper`/`matchit`/`axum`; `Response` ou `IntoResponse` próprios; WAF; orquestração de
agente; implementação de MCP/AG-UI no contrato; autorização global por ordem de middleware; knob de
segurança por módulo; identidade, MFA ou gestão de segredo; anti-DDoS, bot detection ou reputação de
IP. O README e `MODULE.md` já fecham isso; a tese reforça que segurança não é campo `security.*` nem
projeção paralela.

## 5. Fronteira com os outros contratos

O crate de contrato não depende de `auy`, `auth-auy`, `template-auy` ou `html-auy`
(`01-defesa-e-desempenho.md` §3). A integração acontece por portas no root:

| Contrato | Porta | Quem implementa |
|---|---|---|
| `auth-auy` | `Authorizer` devolvendo uma decisão opaca | adaptador/composition root |
| `input-auy` | validação de `Input` | módulo consumidor |
| `html-auy` | nonce e conteúdo já escapado | projeção do consumidor |
| `auth-auy` (cookie) | valor e política do cookie | root, nunca o request |

Registry, `AuthRequirement` ou header nunca concedem permissão: o destino autoriza.

## 6. Revisão dos `docs/design`

Achados da leitura de `00`–`07` contra a tese e entre si. "Resolvido" significa que a decisão está
fixada; "aberto" significa que a implementação deve fechar antes do código correspondente.

| # | Achado | Resolução | Status |
|---|---|---|---|
| R1 | `01-defesa` §3 proíbe dependência de `auth-auy` no contrato; `04` §2.2 usa `auth_auy::Decision` no estágio 4 | contrato define porta `Authorizer`; `auth-auy` entra no adaptador/root; `Authorization`/`Grant` levam mecanismo e contexto opaco | resolvido em ADR 0018 |
| R2 | `04` §2.1 põe CSRF no estágio 8; `07` dizia "parte da decisão de auth" | origem antes da auth; token após o parse do corpo e antes do efeito | resolvido em `07` |
| R3 | `04` §2.2 diz que rate limit não é autorização; `07` o colocava na `Decision` | rate limit e IP policy são política do adaptador; negam, não concedem | resolvido em `07` |
| R4 | `04` §2.4 proíbe `Vary: Cookie` em cache compartilhado; `07` mandava `Vary: Cookie, Origin` | autenticado é `private`/`no-store`; `Vary: Cookie` só em cache privado | resolvido em `07` |
| R5 | `01`/`MODULE.md` dizem que o adaptador deriva headers; `04` §2.3 atribui CSP a `template-auy`/`html-auy` | router projeta o conjunto canônico; `html-auy` fornece nonce e escaping; template não escolhe header | aberto (P5) |
| R6 | `00` §5 mantém `const PATH` em `RouteSpec`; `03` D4 remove em favor de `Params::PATH` | `03` prevalece: uma verdade, `TypedPath` | aberto (P1) |
| R7 | `MODULE.md` `read_first` nomeia `mount.rs`, `mount.test`, `headers.rs`; `03` §6 propõe outra árvore | atualizar `read_first` para ≤ 5 arquivos reais; `mount.test` não é arquivo Rust válido | aberto (P0) |
| R8 | `03` D10 exige validador declarado; `04` §2.4 fala em bytes canônicos de SSR | versão de representação declarada no `CachePlan`; nunca `sha256(body)` por request | aberto (P4) |
| R9 | IDs de ADR colidem: `00` §4 usa 001–012, `03` §7 usa 001–008, `04` §5 acrescenta 009–015 | ledger único no plano de implementação, com IDs renumerados | aberto (implementação) |
| R10 | `OPTIONS`/preflight, `TRACE`, `CONNECT` e validação de `Host` não estão especificados | P6 define preflight com `Vary: Origin`, rejeita `TRACE`/`CONNECT`, valida `Host`/absolute-form | aberto (P6) |
| R11 | Normalização de path (percent-encoding, `..`, `\`, NUL, barras duplicadas) não está especificada | normalizar antes do `matchit` e rejeitar traversal; asset é chave de manifesto | aberto (P2/P5) |
| R12 | `07` dizia `__Http-` para origem não TLS; a skill e a spec exigem `Secure` + `HttpOnly` | `__Host-` por default; `__Http-`/`__Host-Http-` conforme escopo | resolvido em `07` |

O que está consistente e deve ser fixado como teste, não rediscutido: `405` antes de `401`, `401`
antes de ler o corpo, `HEAD`/`304` antes do caso de uso, precedência do `matchit`, `merge` absoluto
sem `nest` dinâmico, trailing slash estrito.

## 7. Decisões pendentes

| ID | Decisão | Alternativas reais | Gatilho |
|---|---|---|---|
| D-A1 | Porta de autorização | trait própria vs tipo genérico vs depender de `auth-auy` | R1 |
| D-A2 | Dono da projeção de headers | router vs `html-auy` vs template | R5 |
| D-A3 | Conjunto canônico novo | manter os quatro atuais vs acrescentar CSP/COOP/CORP/Permissions-Policy | ADR de header |
| D-A4 | Prefixo de cookie | `__Host-` only vs `__Host-` + `__Http-` conforme escopo | sessão cross-path |
| D-A5 | Validador de SSR | versão declarada vs hash de representação em build | R8 |
| D-A6 | Leitura da cadeia de proxy | `Forwarded` vs `X-Forwarded-For` vs ambos | deploy real |
| D-A7 | Rate limit na saturação | fail-open vs fail-closed | disponibilidade declarada |

## 8. Limites honestos

Nada aqui foi medido nem implementado. A tese prova forma, não resistência a ataque real. O kit de
conformidade só vale depois de rodar; o teste de remoção só vale com baseline `axum` medido. Se o
kit passar em um adaptador mínimo de `axum`, este documento perde a razão principal e o projeto
deve encolher para uma biblioteca de testes, não para um router.
