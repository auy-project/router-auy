# 0007 — Validação declarativa de entrada e saída

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

`RouteSpec` já declara `Body` e `Output`, mas `0.2.0` ainda só valida parâmetros de path antes do
handler. Corpo e query são lidos quando o handler chama `Ctx::json`/`query`; uma request inválida
pode, portanto, chegar até o caso de uso. A saída é fixada em `Response`, então o registry não
conhece a forma que a operação promete.

## Pedido

Permitir `#[route(..., body = T, query = Q, output = T)]`, com validação de entrada no adaptador
antes do handler e saída ligada ao tipo declarado via `Project`.

## População afetada

Integrador que escreve a operação e pessoa usuária cuja requisição inválida deve ser recusada sem
efeito. O integrador passa a declarar a forma no mesmo atributo; a pessoa usuária deixa de depender
de validação tardia dentro do handler.

## Oráculo

**Derivado** de `docs/design/01-defesa-e-desempenho.md` (“input validado no adaptador antes do caso
de uso”) e de `09-ergonomia.md` E5/E7: erro cedo, um contexto por operação, sem segunda linguagem
de validação.

## Contraexemplo

Payload inválido que executa o handler e grava no ledger; `If-None-Match` avaliado depois de o
handler já ter consultado o banco; DTO de resposta diferente do tipo registrado.

## Alternativas reais

1. Trazer Standard Schema/Zod para Rust. Rejeitada: segundo sistema de validação e segunda verdade.
2. Exigir que todo handler chame `ctx.json`/`ctx.query` manualmente. Rejeitada: deixa a garantia
   fora do contrato e dependente de disciplina.
3. Fazer reflexão/strip de campos em runtime. Rejeitada: custo, não determinismo e falsa sensação de
   segurança; serde já omite campos não declarados.

## Escolha

`RouteSpec` ganha `DECLARED_QUERY`, `DECLARED_BODY` e `type Query` com defaults fechados. Quando
declarados, o adaptador faz a extração uma vez, dentro do orçamento de corpo, insere o valor tipado
nas extensões da request e expõe `Ctx::decoded_query()`/`Ctx::decoded_body()`. O handler não
reparseia. `output = T` gera um wrapper que aplica `Project::project` e mantém `RouteResult`
como única assinatura de montagem.

Serde continua sendo a única fonte de schema. Não há `deny_unknown_fields` por default; campos não
declarados são descartados pelo tipo.

## Consequência

- Nova invariante `route.validation.before_effect` com teste que prova que payload inválido não
  executa o handler.
- `Ctx` ganha três acessores somente-leitura; nenhum `parts_mut()` ou mapa mutável vaza.
- Saída tipada é registrada, mas não gera cliente RPC nem schema runtime.

## Não provado

Que a projeção de saída sirva a ferramentas de build; `auy gen` não existe neste workspace. A
validação de multipart/upload fica fora desta ADR.

## Gatilho de reavaliação

Necessidade real de multipart, schema publicado para clientes ou validação por domínio que não caiba
em serde; nenhum dos dois entra sem nova ADR.
