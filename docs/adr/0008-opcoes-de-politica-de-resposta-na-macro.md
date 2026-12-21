# 0008 — Opções de política de resposta na macro

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

O `fire-test` migrou para a superfície v2 como teste final antes da publicação. Dezesseis das
dezessete operações precisavam de constantes de `RouteSpec` que `#[route]` não emitia: `VARY`,
`HANDLER_CACHE`, `CONTENT_TYPE`, `PRELOAD`, `HEAD_STATIC`, `COOKIE`, `FORM_METHOD`, `INDEXABLE` e
`CachePlan::last_modified`. Sem elas, a migração exigiria `impl RouteSpec` manual, voltando à
cerimônia que a ADR 0004 removeu. `Ctx::from_request` também recebia `&S` e descartava o estado,
obrigando extractor paralelo.

## Pedido

Manter toda a declaração da operação no atributo `#[route]`, incluindo a política de resposta, e
permitir que um handler com `Ctx<R>` leia o estado do app sem segundo extractor. Quem fica de fora:
consumidor que depende da superfície 0.1.0, já retirada em 0004.

## População afetada

Integrador que declara rotas e equipe que mantém o harness de pintura. O integrador passa a escrever
a política no mesmo atributo; a equipe deixa de manter impls manuais. Nenhuma pessoa usuária muda de
meio: status, headers e validação permanecem os mesmos.

## Oráculo

**Derivado** de `docs/09-ergonomia.md` E2/E7/E11 e da ADR 0007: uma forma de declarar, um contexto
por operação e o tipo faz o trabalho. O oráculo não prova ergonomia percebida por pessoas.

## Contraexemplo

`#[route(..., vary = ["accept-encoding"])]` compila, mas o registry não registra `VARY`;
`head_static = true` ainda executa o handler; `ctx.extension::<State<Arc<Site>>>()` devolve `None`;
`Range: bytes=0-1,3-4` devolve `416` em vez da representação completa.

## Alternativa real

Manter `impl RouteSpec` manual para as operações especiais e usar `mount_raw` com `State<S>`.
Rejeitada: reintroduz duas formas de declarar a mesma operação, quebra a regra de uma entrada e
deixa o registry auditable só por convenção.

## Escolha

`#[route]` passa a aceitar `last_modified = seconds`, `handler_cache = bool`, `head_static = bool`,
`content_type = "type"`, `vary = ["header", ...]`, `cookie = session("name")`,
`form_method = ignore|put|put_patch|put_patch_delete`, `preload = ["path", ...]` e
`indexable = bool`. `ROUTE_OPTIONS` lista todas as opções na mensagem de erro. `Ctx::from_request`
passa a inserir `State<S>` nas extensões da request quando `S: Clone + Send + Sync + 'static`.

Três correções de comportamento vieram com a migração: `HEAD_STATIC` não executa o handler,
`Range` com várias faixas é ignorado conforme RFC 9110 §14.2, e `Vary: Origin` só é emitido para
origem cross-origin declarada.

`CONTENT_LENGTH`, `CSP` customizado, `CSRF` de rota e `SPECULATION_RULES` continuam fora da macro:
nenhum caso real do fire-test os exige. Entram por nova ADR quando o uso aparecer.

## Consequência

- `fire-test/app/src/site.rs` usa apenas `#[route]`, `scope!`, `#[app]` e `Ctx<R>`.
- As 19 asserções HTTP do fire-test permanecem idênticas.
- Novos testes de parser e de macro-core cobrem cada opção; o harness cobre o comportamento.
- Nenhum `mount_raw`, `into_axum`, `params!` ou `route!` volta à superfície de consumo.

## Não provado

Que as opções cubram todo `RouteSpec`: quatro constantes seguem fora da macro. Não há medição de
ergonomia percebida nem evidência de uso por outras populações além do harness local.

## Gatilho de reavaliação

Novo consumidor precisar de `CONTENT_LENGTH`, `CSP` customizado, `CSRF` de rota ou
`SPECULATION_RULES`; divergência entre opção declarada e constante registrada; ou falha do
fire-test após mudança de defaults.
