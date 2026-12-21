# 0006 — Hardening após auditoria das referências externas

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

Sete documentos de referência (app, roteamento, contexto, request, exceções, middleware e boas
práticas) foram auditados por agentes separados contra o código v2. A maior parte da superfície
externa é inferior aos invariantes do projeto, mas a auditoria encontrou falhas reais no que já
havia sido implementado: `Origin` fail-open, bearer sintático dispensando CSRF, middleware fora do
orçamento, ETag insensível a `Vary`, envelope HTTP com diagnóstico interno, nonce com `Debug`,
sintaxe de path não suportada aceita pela macro e middleware global aplicado depois do mount.

## Pedido

Corrigir cada falha no menor diff possível, sem importar a superfície mutável das referências e sem
criar segundo roteador, segundo schema ou segunda linguagem de path.

## População afetada

Pessoa usuária em requisição autenticada ou com representação variada por idioma; integrador que
declara middleware ou path; operador que lê logs e respostas de erro. A pessoa usuária deixa de
ficar exposta a CSRF por header forjado e a 304 entre variantes; o integrador passa a receber erro
de compilação para sintaxe não suportada.

## Oráculo

**Derivado** de `route.authority.before_effect`, `route.headers.canonical`,
`route.registry.closed`, `route.no_runtime_path_compiler`, da política de redação em
`project-guidelines/docs/05-observabilidade.md` e de `09-ergonomia.md` E5/E15.

## Contraexemplo

`Origin` com bytes inválidos sendo aceito, `Authorization: Bearer x` forjado pulando CSRF, um
middleware pendurado ignorando `TIMEOUT` e `max_concurrent`, `If-None-Match` da variante A
respondendo 304 para a variante B, ou `reproduce: "cargo test …"` no corpo HTTP.

## Alternativas reais

1. Copiar `app.use`, `HTTPException`, `c.var` e `parseBody` das referências. Rejeitada: ordem de
   registro vira autoridade, erro perde código de máquina e o mapa global tipado mente em runtime.
2. Corrigir só os erros visíveis ao consumidor. Rejeitada: falhas de autoridade e cache não são
   visíveis em teste comum e continuam exploráveis.
3. Criar um roteador/validador próprio para aceitar regex e opcionais. Rejeitada: quebra a fonte
   única `axum`/`matchit`/serde e reintroduz ReDoS/segunda verdade.

## Escolha

- Origem presente e inválida é negada; bearer só conta quando verificado pelo authorizer.
- Middleware entra no permit e no timeout da rota, depois de autoridade e do atalho `304`.
- Validador de cache inclui `Vary` de forma ordenada; `HANDLER_CACHE` emite `Vary`.
- Envelope HTTP omite `reproduce` e hints de boot; envelope de diagnóstico os mantém.
- Macro recusa sintaxe de path não suportada e preserva paths qualificados de middleware.
- `#[app(middleware = [...])]` passa a aplicar middleware global antes do despacho.
- `CspNonce` tem `Debug` redigido.

## Consequência

- Novas invariantes em `MODULE.md`, cada uma com teste nomeado.
- Novas variantes de erro para 413/415 e mudança observável em respostas de erro; registradas no
  changelog como correção de comportamento dentro de `0.2.0`, ainda não publicado.
- Nenhuma API das referências externas entra na superfície.

## Não provado

Que as novas respostas sejam compreendidas por clientes reais; nível E continua `not_verified` sem
estudo com pessoas afetadas. A ausência de vazamento é provada por teste de saída, não por análise
de todos os logs possíveis de um consumidor.

## Gatilho de reavaliação

Necessidade medida de regex/opcionais/catch-all, bearer sem CSRF por decisão de authorizer, ou
middleware com resposta própria; cada caso volta à ADR antes de código.
