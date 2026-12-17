# router-auy — plano de implementação

> **Status: plano histórico, não contrato.** Norma: `MODULE.md` e `../../AIOA-thesis/`.
> O crate existe e o gate local está em `tools/verify.sh`; números e critérios ainda não
> publicados continuam não medidos. O desenho de base está em [`../design/`](../design/);
> este diretório não substitui os invariantes.

## 1. Para que serve

Transformar os documentos de desenho em uma cadeia executável, sequencial e verificável para
implementar o `router-auy` de ponta a ponta e depois integrá-lo ao `fire-test`.

Cada fase tem objetivo, entregáveis, DoD e critério de validação. Uma fase só termina quando o
critério roda e passa; "código escrito" não é DoD.

## 2. Fontes e ordem de leitura

| Ordem | Documento | O que fixa |
|---|---|---|
| 1 | `MODULE.md` | invariantes e contrato do módulo |
| 2 | [`../../AIOA-thesis/tese/07-confianca.md`](../../AIOA-thesis/tese/07-confianca.md) | fronteiras de linguagem, efeito e proveniência |
| 3 | [`../../AIOA-thesis/tese/23-seguranca-operacional.md`](../../AIOA-thesis/tese/23-seguranca-operacional.md) | adaptador valida, destino autoriza |
| 4 | [`../design/03-rascunho-inicial.md`](../design/03-rascunho-inicial.md) | contrato mínimo e decisões D1–D17 |
| 5 | [`../design/04-tres-frentes-e-fire-test.md`](../design/04-tres-frentes-e-fire-test.md) | frentes, estágios e necessidades N1–N14 |
| 6 | [`../design/07-hardening-em-profundidade.md`](../design/07-hardening-em-profundidade.md) | CSRF, XSS, headers, IP, boot |
| 7 | [`../design/08-adaptador-e-conformidade.md`](../design/08-adaptador-e-conformidade.md) | justificação, conformidade e revisão R1–R12 |
| 8 | [`01-cadeia.md`](01-cadeia.md) | fases P0–P10 com DoD |
| 9 | [`02-validacao.md`](02-validacao.md) | gates, matriz de conformidade, ADRs |
| 10 | [`03-fire-test.md`](03-fire-test.md) | integração e critério de paridade |

## 3. Regras que valem em toda fase

1. **Base vermelha primeiro.** O teste nomeado existe e falha antes da implementação.
2. **ADR no mesmo diff.** Mudança de contrato, costura ou afrouxamento de default vem acompanhada
   da decisão.
3. **Nenhum gate novo sem teste de remoção.** Se desligar não muda diff, erro ou custo, o gate sai.
4. **`verify` é o único sinal de pronto.** Teste verde fora dele é informação.
5. **Derivados nunca são editados à mão.** Golden, sidecar, índice e superfície saem de `auy gen`.
6. **Orçamentos são do contrato.** ≤ 5 arquivos abertos, `ctx --brief` ≤ 12.288 bytes, `ctx` < 1 s,
   `verify --strict` < 60 s, duas execuções idênticas.
7. **Sem dependência proibida no contrato.** Nada de `auy`, `auth-auy`, `template-auy` ou
   `html-auy` no crate de contrato; integração por porta no root.
8. **Quem fica de fora.** Toda camada tocada responde à pergunta de exclusão e muda contrato ou
   gerador, não um relatório.

## 4. Sequência

| Fase | Entrega | Gate de saída |
|---|---|---|
| P0 | base do módulo e do crate | `ctx --brief` dentro do orçamento e `cargo check` |
| P1 | contrato selado | testes de tipo e `trybuild` selado |
| P2 | montagem e registry fechado | `dispatch.unknown_operation_fails_loud` |
| P3 | params tipados e link | `ui.path_string_rejected`, `link.renamed_route_breaks_compile` |
| P4 | condicional, `HEAD`, `Range` | `cache.conditional_skips_use_case` |
| P5 | política de resposta | `headers.canonical_order`, `cookie.scoped_by_root` |
| P6 | autoridade e hardening | `auth.order_does_not_grant`, `csrf.before_effect` |
| P7 | projeções de IA | `mcp.tool_outside_registry`, `projection.parity` |
| P8 | derivados, golden e gates | `verify module=route --strict` duas vezes |
| P9 | medição e remoção | números com runner, commit e população |
| P10 | integração ao `fire-test` | paridade observável e nenhum achado aberto |

## 5. Definição de pronto global

- `cargo run -p auy -- verify module=route --strict` verde duas vezes seguidas, mesmo golden, < 60 s.
- `ctx --brief` ≤ 12.288 bytes, ≤ 5 arquivos, termina em `verify`.
- Cada invariante de `MODULE.md` tem teste nomeado e evidência.
- Nenhuma ferramenta aberta no registro de funções.
- `secrets.absent` verde com CLI e golden.
- Superfície de IA derivada do registry, com paridade provada entre projeções.
- `fire-test` consome o router com paridade observável e achados de §2.6 fechados.
- Toda medição publicada tem instrumento, `git_sha`, versão pinned e população.
