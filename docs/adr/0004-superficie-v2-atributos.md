# 0004 — Superfície v2: atributos, escopo explícito e defaults fechados

**Status:** aceita para `router-auy` `0.2.0`. Implementação em andamento neste diff.

## Gatilho

`0.1.0` expunha duas formas de declarar a mesma operação (`get_route!`/`route!` e `impl RouteSpec`
manual) e duas formas de montar (`mount` inferido e `mount_raw`). O integrador pagava cerimônia
para acertar, e o atalho curto decidia `Public` por uma macro cujo nome não dizia autoridade.

## Pedido

Uma única superfície de declaração:

- `#[router_auy::route(...)]` na struct de parâmetros;
- `#[router_auy::middleware]` em funções de política nomeadas;
- `#[router_auy::app(...)]` na função construtora;
- `scope! { routes: [...] }` como lista explícita de rotas.

Quebra total autorizada: sem retrocompatibilidade, sem alias, sem modo legado. Versão `0.2.0`.

## População afetada

Integrador que escreve a primeira rota; mantenedor que revisa o registry; operador que publica.
O integrador passa a escrever menos linhas e a ver autoridade no `#[route]`. O operador passa a
publicar três crates do grafo (`commons-auy`, `router-auy-macros`, `router-auy`) na ordem de
folha para raiz.

## Oráculo

**Derivado** de `project-guidelines/docs/09-ergonomia.md` E1/E2/E3/E15 e de
`11-publicacao-semver.md` §1: em `0.y`, quebra sobe `y`; um atalho não decide permissão; duas
formas de fazer a mesma coisa são dívida.

## Contraexemplo

`#[route]` convivendo com `get_route!`, `scope!` descobrindo rotas por varredura global, ou
`#[route(GET, "/publico", ...)]` compilando com sessão opcional por default — todos falham em
revisão.

## Alternativas reais

1. Manter `macro_rules!` e só renomear. Rejeitada: não traz `METHOD`, middleware nomeado nem
   verificação de duplicidade no ponto de declaração.
2. Atributo com registro global (`inventory`/`linkme`). Rejeitada: `unmatched.operation` passaria
   a depender de linkagem e testes deixariam de ser isolados.
3. Atributo apenas no handler. Rejeitada: o contrato ficaria separado do tipo de parâmetros e
   exigiria uma convenção de nomes escondida para ligar os dois.

## Escolha

O atributo decora a struct de parâmetros e gera `Sealed`, `PathParams`, `RouteSpec` e um
`TypedRoute` com metadados const. `scope!` recebe a lista de tipos, prova ausência de conflito em
const e chama `TypedRoute::mount`. Middleware é função tipada executada depois da autoridade e da
decisão condicional, nunca camada ambiente. `#[app]` transforma o corpo da função construtora em
`Routes -> finish()`, preservando `Result`.

Defaults: `AUTH = Authenticated`; `EFFECT` derivado do método (`GET/HEAD/OPTIONS` leem, demais
mutam); `CACHE = Private`, com resolução automática para `Public(max_age=60)` apenas em leitura
pública; origem `SameOrigin`, CSP `STRICT` e CSRF herdado, sem opt-out. Configuração fina é
explícita e tipada.

## Consequência

- `mount`, `mount_raw`, `get_route!`, `route!` e `params!` saem da superfície pública.
- `0.2.0` é quebra declarada; `0.1.0` permanece imutável.
- Os crates de macro entram no grafo publicado com `version` e `publish = ["crates-io"]`.
- `MODULE.md` passa a nomear os quatro itens públicos novos e os invariantes de default, dedupe,
  middleware e query repetida.

## Não provado

Que o consumidor real achou o caminho mais curto; nível E permanece `not_verified` sem medição com
pessoas afetadas. A contagem de linhas do exemplo é revisão declarada, não evidência de uso.

## Gatilho de reavaliação

Dois jeitos de declarar a mesma operação voltarem a aparecer, ou necessidade medida de registro
global entre crates separados.
