# router-auy — integração profunda com IA

> **Estado:** proposta de desenho. Não é contrato, não ativa gate, não autoriza release.
> **Norma:** [`../../MODULE.md`](../../MODULE.md) e `../../../AIOA-thesis/tese/`; em divergência, o
> `MODULE.md` prevalece.
> **Documento de conjunto:** [`../../../FRAMEWORK/docs/design/07-integracao-ia-profunda.md`](../../../FRAMEWORK/docs/design/07-integracao-ia-profunda.md).

## 1. O que este crate possui neste elo

Roteamento seguro e tipado sobre `axum`. Em IA, ele é a **única borda** pela qual o agente entra: página WebMCP, endpoint MCP de backend e stream AG-UI são rotas da mesma tabela de operações.

Invariantes do manifesto usadas aqui: `route.typed.params`, `route.registry.closed`,
`route.link.typed`, `route.headers.canonical`, `route.cookie.scoped`,
`route.validation.before_effect`, `route.no_path_compiler`, `route.conditional.before_use_case`
([`../../MODULE.md:19-34`](../../MODULE.md)).

## 2. Fronteira

**Entra:** `RouteSpec` por operação, registry fechado, link tipado, política de headers e cookies,
validação de entrada antes do caso de uso, `GET`/`POST`, `304`/`HEAD`.

**Não entra:** regra de negócio, HTML, CSS, banco, implementação de MCP/AG-UI, autenticação própria,
URL livre, destino escolhido pelo modelo, rate limit global como autoridade.

## 3. As três rotas do agente

| Rota | Meio | Regra |
|---|---|---|
| **Página com WebMCP** | `GET` HTML same-origin | expõe só operações do registro; origem do manifesto |
| **Endpoint MCP** | `POST` JSON-RPC, same-origin ou origem declarada | tool name é `operation.id`; input validado antes do caso de uso |
| **Stream AG-UI** | `GET` SSE, same-origin | eventos projetados; sem estado serializado no cliente; orçamento de conexão |

Todas passam pela mesma ordem: registro fechado → validação → política por requisição → caso de uso.
Nenhuma tem caminho preferencial por ser "de IA".

## 4. Contrato proposto (não normativo hoje)

```text
OriginPolicy  { allowed: &'static [Origin] }        // derivada do manifesto, nunca do request
SsePolicy     { max_duration: Duration, max_events: u32, heartbeat: Duration, backpressure: Closed }
AgentRoute    { spec: RouteSpec, origins: OriginPolicy, decision: auth_auy::Decision }
StreamFrame   { seq: u64, event: AgentEvent, budget_used: Budget }
```

`AgentRoute` não é um segundo roteador: é um `RouteSpec` com política adicional. O adaptador AG-UI e o `rmcp` ficam no papel mundo; o crate não conhece o protocolo.

## 5. Regras de borda que precisam de teste

1. **Same-origin por default.** Origem fora de `OriginPolicy` não recebe página nem endpoint; CORS não é usado como autorização.
2. **Auth por requisição.** Cada chamada de agente passa por `auth_auy::Decision`; presença de sessão não é autoridade.
3. **Stream orçado.** Toda conexão SSE declara duração, número máximo de eventos e heartbeat; cliente cancelado libera recurso; sem `while true` sem teto.
4. **Backpressure fechada.** Fila cheia produz evento de erro estruturado e fecha; nunca buffer ilimitado.
5. **Sem URL livre.** O caminho do endpoint vem do registro; o modelo não fornece URL, host, porta ou credencial.
6. **Validação antes do efeito.** Input inválido falha antes do caso de uso, com envelope estruturado.
7. **Headers canônicos.** CSP, `Referrer-Policy`, `X-Content-Type-Options` e `frame-ancestors` são derivados no adaptador; `frame-ancestors` impede o agente de embutir a página em origem alheia.
8. **Condicional antes do trabalho.** `If-None-Match`/`HEAD` resolvem antes de tocar banco ou renderizar.
9. **Sem `Response` própria.** A resposta é a do `axum`, com política derivada; não há segundo `IntoResponse`.

## 6. Ameaças e provas

| Ameaça | Mecanismo | Prova proposta |
|---|---|---|
| Origem falsa expõe agente | `OriginPolicy` do manifesto | `Origin` fora da lista falha |
| Agente sem identidade | decisão por requisição | rota sem `Delegation` falha |
| Stream infinito | `SsePolicy` com teto | conexão encerra no teto; cancelamento libera |
| URL escolhida pelo modelo | registry fechado | `unmatched.operation` com opções |
| Input cru chega ao caso de uso | validação no adaptador | campo não declarado é descartado |
| Cache compartilhado vaza sessão | `Vary` fechado, `private` por padrão | sessão diferente não compartilha |
| Banner de cookie/consentimento como bloqueio | fluxo sem modal obrigatório | página funciona sem JS e sem consentimento condicional |

## 7. Gates

Nenhum gate novo. `route.registry.closed` e os demais já valem. Candidatos futuros, só com medição:
`route.agent.origin` e `route.sse.budget`.

## 8. Limites honestos

- Rate limit e WAF volumétrico são do adaptador/CDN, não do núcleo.
- Streaming longo custa conexão e memória; o orçamento limita, não elimina o custo.
- O crate não prova resistência a abuso de origem; prova a política declarada.
- Protocolo muda: a versão de AG-UI/MCP é fixada no adaptador, não no contrato.

## 9. Próximo comando

```bash
cargo run -p auy -- ctx module=route --brief
cargo nextest run -E 'package(router-auy)'
cargo run -p auy -- verify module=route --strict
```
