# router-auy — os dez pontos de entrega sob Web Vitals

> **Status: rascunho de desenho, não é contrato nem medição.** Norma: `MODULE.md` e `../AIOA-thesis/`.
> Continua [`04-tres-frentes-e-fire-test.md`](04-tres-frentes-e-fire-test.md) §8. Nenhum número
> deste documento foi medido neste projeto; limiares citados são os publicados pelo web.dev.
> Referências: [Web Vitals](https://web.dev/articles/vitals), [LCP](https://web.dev/articles/lcp),
> [TTFB](https://web.dev/articles/ttfb), [limiares das métricas](https://web.dev/articles/defining-core-web-vitals-thresholds),
> [103 no MDN](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Status/103),
> [`on_informational` do hyper](https://docs.rs/hyper/latest/hyper/ext/fn.on_informational.html),
> [issue 3237 do axum](https://github.com/tokio-rs/axum/issues/3237),
> [`Speculation-Rules`](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Speculation-Rules),
> [RFC 9218 (Priority)](https://www.rfc-editor.org/rfc/rfc9218.html).

## 0. Veredito

Web Vitals são **de campo**, no **p75 das visitas**, segmentados por mobile e desktop. Laboratório
(`Lighthouse`, Playwright, `oha`) é proxy para achar regressão, nunca substituto do CrUX/RUM. O
`router-auy` não "possui LCP": ele possui o **TTFB**, a **descoberta de recursos**, a **revalidação**
e a **estabilidade da resposta**. LCP, INP e CLS são majoritariamente decididos por `html-auy`,
`css-auy`, `template-auy` e pelo JavaScript do consumidor.

| Métrica | Limiar "bom" | Quem decide | O que o router possui |
|---|---|---|---|
| **TTFB** | ≤ 800 ms | router + CDN + caso de uso | match barato, `304`/`HEAD` antes do caso de uso, streaming, keep-alive, orçamento, ausência de blocking |
| **FCP** | ≤ 1,8 s | router + html/css | TTFB, compressão, `Content-Type` cedo, sem redirect |
| **LCP** | ≤ 2,5 s | router + html + build + CDN | TTFB, `103`/`Link` de preload, cache imutável, variantes de imagem |
| **INP** | ≤ 200 ms | template/html + JS do consumidor | tempo de resposta de interações, `304`, HTTP/2, regras de especulação |
| **CLS** | ≤ 0,1 | html/css/template | charset cedo, ordem do stream, sem redirect/interstitial |
| **TBT** (lab) | proxy de INP | html/template | não é do router |

O princípio que organiza tudo: **otimizar Web Vitals é remover trabalho do caminho crítico**, não
adicionar recursos. A melhor resposta do router para LCP repetido é `304`; para LCP novo, é entregar
o documento e os recursos críticos mais cedo; para INP, é não atrasar a resposta da interação; para
CLS, é não reordenar o que já foi pintado.

## 1. Como isso respeita a tese

- **Nenhum campo novo**: nada de `performance.*` ou `security.*` no manifesto; a política vem dos
  invariantes existentes e do plano de cache declarado (`../FRAMEWORK/docs/design/03-cdn-e-edge.md`).
- **Contrato único**: a mesma operação alimenta HTTP, link, cache, MCP e AG-UI; não existe "build de
  performance" paralelo.
- **Orçamento declarado**: tempo, corpo, concorrência e fila são teto de contrato, não configuração
  solta (`../AIOA-thesis/AGENTS.md:174-179`).
- **Medição com proveniência**: runner, commit, população e payload antes de qualquer número.
- **Exclusão**: o p75 inclui aparelho barato, rede lenta, leitor de tela e economia de dados; otimizar
  para a máquina do desenvolvedor é otimizar para quem já é rápido.

## 2. Os dez pontos, um a um

### P1. Runtime Tokio multi-thread, `max_blocking_threads` limitado

**Web Vitals.** Afeta TTFB de cauda: um worker ocupado atrasa todas as tarefas daquela thread.

**Abordagem.** O runtime pertence ao binário, não ao crate. `worker_threads = available_parallelism`,
`max_blocking_threads` pequeno e instrumentado, `enable_all`, nomes de thread, `tokio-console` em
dev. Nunca `block_on` dentro de async nem runtime aninhado. Se um pool de CPU for necessário para
render, ele é explícito e limitado, não `spawn_blocking` ilimitado.

**Prova.** Contador de tarefas em voo e de threads de blocking sob carga; p99 de TTFB com e sem o
pool de render.

**Limite.** Tokio não acelera CPU. Em SSR pesado, mais workers não aumentam throughput além dos núcleos.

### P2. Nada de blocking no async

**Web Vitals.** O pior destruidor de TTFB e de INP: `fs::read`, `sha256` de corpo, DB síncrono,
`std::thread::sleep`, DNS síncrono. Uma chamada bloqueante paralisa o worker inteiro.

**Abordagem.** Pré-computar no build: ETag, tamanho, MIME, SRI, manifesto de assets. No request,
usar I/O assíncrono; `spawn_blocking` só para syscall inevitável, com fila limitada e timeout. Render
é CPU: se curto, inline; se longo, pool de CPU limitado com orçamento — decidir por medição. O
`fire-test` faz `fs::read` + `sha256` por requisição (`../fire-test/app/src/bin/serve.rs:72-75`); é
o antimodelo.

**Prova.** Teste com instrumentação que falha se `block_in_place`/blocking aparecer no caminho quente;
contador de chamadas ao caso de uso em `304`.

**Limite.** `spawn_blocking` não é mágica: fila cheia vira latência. Limite é parte da prova.

### P3. Sem `spawn` por requisição

**Web Vitals.** Cada `spawn` aloca, desacopla cancelamento e perde backpressure; sob carga, a fila cresce e o p99 explode.

**Abordagem.** O `hyper` já dirige a conexão; o handler é uma future no lugar. `spawn` só para trabalho destacado com orçamento e cancelamento explícitos (flush de telemetria, tarefa de fundo), com `JoinSet` limitado. Concorrência estruturada: se o cliente desconecta, o trabalho cancela. `select!` descarta a future perdedora: toda operação num `select` precisa ser cancellation-safe; canais são bounded.

**Prova.** Teste que aborta a conexão e observa o cancelamento; contagem de tarefas vivas por requisição igual a zero no caminho comum.

**Limite.** Alguns adaptadores exigem tarefa própria; isso é declarado no papel mundo.

### P4. Tudo limitado: corpo, concorrência, tempo e fila

**Web Vitals.** Sob overload, sem limite, todos os percentis degradam. Com limite e load shed, parte das requisições falha rápido (`503` + `Retry-After`) em vez de todas estourarem o timeout.

**Abordagem.** `tower::limit::ConcurrencyLimit`, load shed, timeout por operação, limite de corpo por operação, teto de conexões SSE, fila limitada. Erro estruturado e sem efeito parcial. Rate limit volumétrico é do CDN/edge; o router aplica o orçamento declarado.

**Prova.** Curva de carga com joelho visível: p99 e erro antes/depois do limite; requisição rejeitada não toca o caso de uso.

**Limite.** Limite não cria capacidade; só evita colapso.

### P5. Zero-copy de verdade: `Bytes`, ETag pré-computado, sem clonar corpo

**Web Vitals.** Menos alocação e cópia reduzem CPU e jitter, ajudando TTFB e LCP. Não substitui compressão nem early flush.

**Abordagem.** `bytes::Bytes` para corpo; `&'static str`/`HeaderValue` estáticos; sem `format!` por requisição; ETag do manifesto; sem reencodar HTML; `Content-Length` quando conhecido, stream quando não. Asset pequeno em memória; grande por stream. Reservar os primeiros ~14 KB (janela inicial de congestionamento TCP) para `<head>`, CSS crítico e HTML acima da dobra, nessa ordem de flush. Medir `allocations_per_request` antes de alegar ganho.

**Prova.** Contador de alocações por requisição; perfil de CPU no caminho quente; nenhuma cópia de corpo no `HEAD`.

**Limite.** Uma cópia a menos não compensa um `await` a mais ou uma compressão por requisição.

### P6. Keep-alive, HTTP/2, TLS no edge, `TCP_NODELAY`, backlog e `ulimit` dimensionados

**Web Vitals.** Cada conexão nova custa RTTs de TCP e TLS antes do primeiro byte; isso entra direto em TTFB e LCP. Reuso e multiplexação amortizam. `TCP_NODELAY` evita atraso de ~40 ms em respostas pequenas e em chunks de streaming.

**Abordagem.** Edge termina TLS, HTTP/2 e HTTP/3, e aplica HSTS/`Alt-Svc`. A origem usa keep-alive em rede privada, `tcp_nodelay(true)`, backlog e `ulimit -n` compatíveis com a concorrência declarada. Limite de conexões por cliente. Sem server push HTTP/2 (morto). Prioridade de resposta é do adaptador (RFC 9218), nunca reordena estágios de autoridade. Se houver proxy na frente, desligar buffering (`flush_interval -1` no Caddy) para não anular o streaming; timeouts de header e corpo contra slowloris. 0-RTT do QUIC combinado com `remote_ip` pode responder 425: IP de request 0-RTT não é autoridade.

**Prova.** Requisições por conexão, tempo de handshake, taxa de reuso; teste de streaming com e sem `TCP_NODELAY`.

**Limite.** HTTP/2 sofre head-of-line no TCP; HTTP/3 é do edge, não da origem.

### P7. Estado compartilhado imutável; nenhum lock global no caminho quente

**Web Vitals.** Contenção de lock aumenta a cauda de TTFB e de INP; `Mutex` atravessando `.await` é risco de deadlock.

**Abordagem.** Configuração construída no boot e compartilhada por `Arc` imutável; estado por requisição na stack; registry congelado em `finish`; `arc_swap` só se recarga real existir; `OnceLock` fora do caminho quente; métricas por contador atômico ou por thread. Nunca segurar `MutexGuard`/`RwLockGuard` através de `.await`; preferir canal bounded a estado mutável compartilhado.

**Prova.** Teste de concorrência que falha se um lock cruzar `.await`; perfil sob carga mostrando ausência de contenção.

**Limite.** `Arc` ainda paga refcount atômico; clone por requisição deve ser mínimo.

### P8. Telemetria amostrada; nunca `Debug` de request por requisição

**Web Vitals.** Logging por requisição rouba CPU e pode bloquear em I/O, piorando TTFB/INP. Mas sem medição não há otimização: o p75 é de campo.

**Abordagem.** `tracing` com campos estáticos, nível desligado em produção; métricas por operação (contagem, `304`, erro, histograma de latência); amostragem declarada; nenhum cookie, prompt, PII ou corpo. `Server-Timing` para diagnóstico (com cuidado de cache). Para campo: endpoint same-origin de RUM, `Reporting-Endpoints`/NEL para erros de rede, sem script inline sob CSP estrita. NEL só vale em origem segura e relata falhas que o log do servidor não vê. Client Hints: `Critical-CH` provoca retry automático no primeiro load e cada hint em `Vary` fragmenta o cache; preferir media query CSS para motion/contraste/tema e pedir hint só quando ele muda bytes. Redação antes da projeção.

**Prova.** Overhead medido com telemetria ligada/desligada; nenhum segredo em log/golden; amostra presente no relatório.

**Limite.** RUM próprio não é CrUX; mede quem tem JS e aceitou a coleta.

### P9. Shutdown gracioso

**Web Vitals.** Deploy ou restart com reset de conexão produz navegação falha, retry e LCP pior. Drenar em voo evita isso.

**Abordagem.** Parar de aceitar, drenar com timeout, `Connection: close` nas keep-alives, encerrar SSE com evento final, flush de telemetria, efeitos idempotentes. `terminationGracePeriod` do orquestrador compatível com o orçamento; anunciar drenagem ao load balancer (health `503`) antes de fechar, e alinhar `shutdown_delay`/grace period do edge.

**Prova.** Teste de sinal no meio de requisições: zero resposta truncada, zero efeito duplicado, SSE fecha limpo.

**Limite.** Timeout de drain maior que o orçamento da operação é obrigatório; senão o teste mente.

### P10. Medir com carga fixada e proveniência

**Web Vitals.** Load test mede TTFB/throughput da origem, não LCP/INP/CLS de campo. Os dois não se substituem.

**Abordagem.** Payload fixo, warmup, múltiplas execuções, p50/p95/p99, erro, CPU, RSS, alocações, runner e commit. `auy measure` com o schema do `FRAMEWORK` (`05-desempenho-e-resiliencia.md` §6). Para CWV de laboratório: Playwright + `web-vitals` com viewport e throttle declarados; usar Regular 3G (750/250 kbps, 100 ms) como piso, não loopback. Para campo: CrUX/RUM com segmentação mobile/desktop e p75.

**Prova.** Mesmo binário e mesmo golden em duas execuções; nenhum número publicado sem runner/commit/população.

**Limite.** Nenhuma medição prova p75 de campo.

## 3. Alavancas HTTP que realmente entregam métricas

| Alavanca | Métrica | Abordagem | Risco / limite |
|---|---|---|---|
| `304`/`HEAD` antes do caso de uso | TTFB, LCP repetido | validador declarado; sem render/DB | validador errado serve conteúdo velho |
| Asset imutável com versão canônica | LCP repetido | `Asset::versioned_url()` no build, `immutable` | sem `?v=` exato o asset é `404`, não revalida |
| Compressão pré-computada (Brotli/`gz`) | FCP, LCP | variantes no build, ETag por encoding, `Vary: Accept-Encoding` | comprimir por request custa CPU |
| Compressão de dicionário (RFC 9842) | LCP repetido | `Use-As-Dictionary` no asset versionado; cliente devolve `Available-Dictionary`; `Content-Encoding: dcb`/`dcz` | suporte varia; dicionário é same-origin |
| `103 Early Hints` + `Link: rel=preload` | LCP | hyper expõe `on_informational`; axum ainda não tem suporte de primeira classe (issue 3237); só recursos públicos e estáticos, nunca URL de sessão | suporte varia por CDN; hint errado desperdiça banda |
| Streaming SSR com flush do `<head>` | TTFB, LCP | chunked, sem buffer de proxy, ordem estável | ETag precisa ser declarado antes; CDN pode bufferizar |
| `stale-while-revalidate`/`stale-if-error` | TTFB repetido | só quando o plano declara | conteúdo velho por janela declarada |
| Speculation Rules (`Speculation-Rules` header) | INP/LCP da próxima navegação | mesmo origin, política explícita, sem página autenticada | API com disponibilidade limitada; prerender executa JS e requests |
| HTTP/3 no edge + `Alt-Svc` | LCP em rede ruim | edge termina; origem não precisa | perda em UDP; não é da origem |
| `Server-Timing`, RUM, NEL | medição | amostrado, sem PII | não é CrUX |
| Shutdown gracioso | confiabilidade | drain com orçamento | não melhora p50 |

**Não fazer:** server push HTTP/2; `Vary` com header arbitrário (incluindo `User-Agent`); `Accept-CH` sem medição e sem `Vary` (fragmenta cache); regras de especulação inline sob CSP estrita sem hash/nonce; prerender de página autenticada; `immutable` em URL sem `?v=` canônico; comprimir imagem em runtime; comprimir duas vezes (origem e edge); cachear resposta com `Set-Cookie`; confiar em IP de request 0-RTT.

## 4. Orçamento e prova

Limiares de campo são do web.dev, não orçamento de origem. O orçamento interno precisa ser menor e medido:

| Alvo | Campo (p75) | Proposta de orçamento interno (a medir) |
|---|---|---|
| TTFB | ≤ 800 ms | origem p75 de poucas dezenas de ms; p99 declarado |
| LCP | ≤ 2,5 s | `304` não executa caso de uso; documento + preload antes do stream |
| INP | ≤ 200 ms | resposta de interação p75 abaixo do orçamento de TTFB |
| CLS | ≤ 0,1 | ordem do stream estável; charset no primeiro chunk |

Matriz mínima de testes: `304`, `HEAD`, asset imutável, `If-Match`, `Range`, compressão, `103`,
streaming, overload com load shed, shutdown, SSE com teto e cancelamento.

## 5. O que não se afirma

- Não há CrUX, RUM nem medição de campo neste repositório; nenhum p75 é afirmado.
- Web Vitals de laboratório não predizem campo; aparelho, rede e extensões mudam o resultado.
- O router não conserta INP de JavaScript nem CLS de CSS; ele não deve piorá-los.
- `103`, especulação e compressão têm suporte variável por navegador/CDN; fixar versão e medir.
- Cache correto não prova hit rate; `304` correto não prova LCP melhor.
- Nenhuma métrica de acessibilidade é substituída por Web Vitals: contraste, foco, leitor de tela e amostragem humana continuam necessários.

## 6. Próximo passo

Implementar primeiro o que é invariante: motor condicional (P2/P10 de `04`), asset por manifesto (P5), orçamento e limites (P4), shutdown (P9). `103` e Speculation Rules entram como política opcional do adaptador, com ADR e medição antes de default. Só então rodar `auy measure` e publicar p50/p95/p99 com runner e commit.

## 7. Enriquecimento das skills locais

As skills em `.agents/skills/` foram lidas como referência, não como contrato. O que acrescenta algo a
esta abordagem:

| Skill local | Achado útil | Onde muda |
|---|---|---|
| `web-performance` | janela inicial de ~14 KB, preload scanner, Regular 3G como piso de teste, Brotli no build/edge | P5, P6, P10 |
| `http-uri` | Compression Dictionary Transport (RFC 9842), validadores forte/fraco, `Range`, Fetch Metadata, Client Hints com `Critical-CH`, NEL/`Reporting-Endpoints`, prefixos `__Http-`/`__Host-Http-` | P4, P5, P6, P8 |
| `web-security-review` | CSP estrita por nonce/hash (nunca `unsafe-inline`), HSTS no edge, CORP/COOP/Permissions-Policy como candidatos que exigem ADR, `__Host-` em todo cookie de sessão | §2 de `04`; P8 |
| `webmcp` | `Permissions-Policy: tools`, `exposedTo` + `fromOrigins`, nome 1–128 `[A-Za-z0-9_.-]`, `readOnlyHint`/`untrustedContentHint`, orçamento de descrição, injeção por metadados e saída | §3 de `04` |
| `caddy` | pré-comprimidos, `flush_interval -1`, timeouts, 0-RTT/425, shutdown delay, TLS no edge | P4, P6, P9 |
| `rust` | cancellation safety, canais bounded, `spawn_blocking` para CPU, nenhum lock através de `await` | P1–P3, P7 |
| `pwa` | Service Worker é camada do consumidor; navigation preload; nunca interceptar `POST` | fora do núcleo enquanto PWA estiver bloqueada por U1/U2 |
| `web-accessibility` | `prefers-*` e `forced-colors` são CSS; não virar `Vary` por default | P8 |
| `protobuf`, `mdn-web-api-docs` | não se aplicam a este elo | — |

Os três achados que mais mudam o desenho: o **orçamento dos primeiros 14 KB** dá um critério concreto
para a ordem de flush do streaming; a **compressão de dicionário** é a única alavanca nova de LCP
repetido que não exige segundo roteador; e **Client Hints com `Critical-CH`** provam que pedir hint
demais custa um retry no primeiro load e fragmenta cache, reforçando a regra de `Vary` fechado.
