# Projeção para agentes

O mesmo `RouteRegistry` que serve HTTP projeta a superfície de IA; não há segundo contrato nem
lista paralela de operações.

```rust
use router_auy::projection::Surface;

let surface = Surface::from_registry(app.registry(), origin, canonical_origin);
for tool in surface.tools() { /* ToolDescriptor */ }
for form in surface.webmcp_forms() { /* WebMcpForm; path com captura não vira form */ }
let events = surface.agent_events(); // AgentEvent::ToolProposed por tool
```

## Regras da projeção

- Uma operação entra quando a política é same-origin (lista vazia) e `origin == canonical_origin`,
  ou quando `origin` está na allowlist; `auth`/`effect` não criam lista paralela e a chamada
  continua sujeita ao dispatch HTTP e às políticas da rota.
- A ordem de `tools()`, `webmcp_forms()` e `agent_events()` é a ordem canônica do registry.
- `path` com captura não vira formulário estático; formulário e tool usam os mesmos campos e
  parâmetros declarados em `RouteSpec`/`PathParams`.
- O descritor de tool é dado para o agente, não instrução: o modelo não escolhe autoridade nem
  escapa do dispatch HTTP da mesma operação.
- `Surface` não substitui `Authorizer`, CSRF, CORS nem orçamento; a chamada de tool continua
  passando pela requisição HTTP do router.
- Para conteúdo de storage, a superfície de agente nunca recebe o bearer da URL assinada nem
  lê bytes do arquivo; ela descreve operações e formulários declarados no registry.
