# Integração ao fire-test

O `fire-test` é a prova de consumo: um servidor mínimo escrito à mão que já demonstra as necessidades
HTTP que o router deve possuir. A integração vale quando o mesmo comportamento observável passa a vir
do `router-auy`, com os achados de `04` §2.6 fechados e sem regressão.

> Gates de golden/CLI e benchmark: `not_run` (dono `auy-router`); próximo comando `./tools/verify.sh --strict`.
>
> **Documento histórico da era 0.1/0.2.** A árvore atual é `0.4.0`; a superfície vigente e o
> contrato estão em [`../../MODULE.md`](../../MODULE.md) e [`../../USAGE.md`](../../USAGE.md).

## Estado registrado na época (histórico)

- O servidor do `fire-test` roda sobre `Routes::new(state)` e `App::serve`; `App` também é
  `Service<Request>` para testes em processo. `App::serve` fornece
  `ConnectInfo<SocketAddr>`; o `fire-test` ainda não declara proxies confiáveis.
- Busca, formulário e echo usam `Ctx<R>`; na época, `route!` cobria método, efeito, corpo e saída e
  `params!` gerava os paths estáticos (esses atalhos foram removidos na superfície v2).
- `fire-test/tools/caddy/check.sh` sobe Caddy em Docker (rede do host, `:26680` pass-through e
  `:26681` com `encode zstd gzip`) e verifica corpo, `ETag`/`304`, `HEAD`, `Range`, gzip, zstd,
  `Vary`, `404`/`405`, `nosniff` e CSP.
- `fire-test/tools/browser/check.js` compara a pintura com o original em três viewports (RMSE 0
  fora a deriva de data documentada).
- Pendente: matriz de paridade formal, benchmark antes/depois e os números de `P9`.

## 1. Estado de partida (histórico)

Conhecido por [`../design/04-tres-frentes-e-fire-test.md`](../design/04-tres-frentes-e-fire-test.md):

- `app/src/bin/serve.rs` é thread por conexão, com I/O bloqueante, hash de corpo por requisição e
  arquivo inteiro em memória.
- `site/integrity.json` cobre 120 arquivos com `sha256`/`sha384`; `<script>` e `<link>` locais têm
  SRI, imagens são cobertas só pelo ETag do servidor.
- A comparação de `If-None-Match` é literal e não cobre lista nem `*`.

Nada disso é medida atual deste plano; é o que os documentos registram. Confirmar no código antes de
mexer.

## 2. Critério de paridade

Para um corpus fixo de requisições (método, path, headers relevantes), comparar antes e depois:

| Dimensão | Critério |
|---|---|
| Status | idêntico, incluindo `304`, `404`, `405` + `Allow` |
| Corpo | byte-idêntico quando `200`; vazio quando `304`/`HEAD` |
| Tipo | mesmo `Content-Type`, com charset |
| SRI | mesmos hashes emitidos para os mesmos assets |
| Condicional | mesmo `ETag` para a mesma representação; `304` só quando devido |
| Idempotência | mesmo efeito para a mesma requisição repetida |
| Headers | conjunto canônico do router; nenhum header perigoso a mais |

Diferença aceitável: `Date`, ordem de headers não semânticos e `ETag` quando o validador muda de
fonte declarada para manifesto — com justificativa e teste de invalidação.

## 3. Sequência

1. **Baseline.** Ler `../../../fire-test/README.md`, rodar a suíte atual e capturar respostas do corpus.
   Nenhum código muda.
2. **Adaptador mínimo.** Binário alternativo com as mesmas rotas montadas via `Routes`, ainda
   servindo assets pelo caminho antigo. Paridade de status e corpo nas rotas dinâmicas.
3. **Assets por manifesto.** Servir `site/integrity.json` como registry fechado de assets, com
   `ETag` do manifesto e `HEAD` sem leitura de corpo. Fechar traversal e chave desconhecida.
4. **Condicional e `HEAD`.** `If-None-Match` completo, `If-Modified-Since` fallback, `304` antes do
   caso de uso, `HEAD` explícito.
5. **Política de resposta.** Headers canônicos, cookies `__Host-`, classes de cache, `Vary` fechado.
6. **CSRF e origem.** Formulário protegido; origem fora da allowlist rejeitada antes do efeito.
7. **Projeções de IA.** Só se o `fire-test` já tiver superfície de agente; caso contrário registrar
   como não aplicável, não inventar.
8. **Remoção.** Apagar `serve.rs` antigo e dependências mortas no mesmo diff que prova paridade.
   Sem shim publicado.

## 4. Prova hostil

| Caso | Expectativa |
|---|---|
| Form cross-origin com cookie válido | `403` antes do efeito |
| Token CSRF ausente, trocado ou replay | `403` |
| Campo refletido com `<script>` | escapado; CSP bloqueia inline |
| `If-None-Match: *` e lista | `304` correto |
| `HEAD` em asset | mesmos headers, sem corpo, sem leitura |
| `../`, `%2e%2e`, `\`, NUL em asset | rejeitado |
| `X-Forwarded-For` de peer não confiável | ignorado |
| Cookie plantado por subdomínio | `__Host-` rejeita |
| `Origin` ausente em `POST` com cookie | token decide; sem token, `403` |
| Método não registrado | `405` + `Allow`, não `401` |

## 5. Prova no browser

Com Playwright, no `fire-test` real:

- CSP estrita: script inline não executa; nonce executa.
- Cookie de sessão `__Host-` é aceito e enviado; cookie sem prefixo não substitui.
- Formulário same-origin passa; cross-origin é rejeitado.
- `304` mantém a página pintada; `HEAD` não altera estado.
- Navegação sem JavaScript continua funcionando onde o `fire-test` já garante SSR.

## 6. Desempenho

- Mesmo runner, commit, carga e payload para `serve.rs` e adaptador.
- Publicar p50/p95/p99, erro, CPU, RSS e alocações.
- Hipótese a testar, não afirmar: remover hash por requisição, I/O bloqueante e leitura de corpo no
  `HEAD` melhora cauda e custo por requisição.
- Se não houver delta, registrar: a integração se justifica por contrato e correção, não por speed.

## 7. Rollback

Durante a migração, manter o binário antigo só na branch de comparação. O diff final remove o
servidor antigo, suas dependências e os caminhos mortos. Não publicar dois servidores nem flag
permanente.

## 8. DoD da integração

- [ ] `fire-test` verde com o adaptador.
- [ ] Matriz de paridade da §2 completa, com diferenças justificadas.
- [ ] Achados de `04` §2.6 fechados ou explicitamente transferidos com dono.
- [ ] Nenhum `fs::read` por requisição de asset; nenhum hash de corpo por requisição.
- [ ] Nenhum I/O bloqueante no async; nenhuma thread por conexão.
- [ ] Casos hostis da §4 passando.
- [ ] Prova no browser da §5 anexada.
- [ ] Benchmark antes/depois com runner e commit.
- [ ] `serve.rs` antigo removido; nenhuma dependência órfã.
- [ ] Documentação do `fire-test` atualizada para o novo modo de rodar.
