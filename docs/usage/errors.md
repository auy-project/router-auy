# Erros e status HTTP

`RouteError` é `non_exhaustive` e cobre registry, manifesto, origem, CSRF, autenticação, step-up de
MFA, request, corpo, limite, path, método, pré-condição e confirmação. O envelope HTTP traz `code`,
`message` e `retryable`; `RouteError::envelope()` (diagnóstico) acrescenta `reproduce` e `hint`. A
resposta HTTP nunca expõe comando de reprodução, dica de boot nem path cru.

Códigos de autenticação estáveis: `auth.unauthenticated`, `auth.forbidden`,
`auth.step_up_required`, `auth.enrollment_required` e `auth.review_required`.

## Erro de domínio

Casos de uso devolvem `RouteError::domain(status, ErrorEnvelope)`:

```rust
use router_auy::prelude::{ErrorEnvelope, RouteError, StatusCode};
use std::borrow::Cow;

let error = RouteError::domain(
    StatusCode::CONFLICT,
    ErrorEnvelope {
        code: "storage.state_conflict",
        message: Cow::Borrowed("conflito de estado"),
        reproduce: Cow::Borrowed("cargo test -p storage-auy --test contract"),
        hint: Some(Cow::Borrowed("releia o ETag observado")),
        retryable: false,
    },
);
```

O status declarado é preservado, `code`/`message`/`retryable` saem no envelope HTTP e
`reproduce`/`hint` ficam só em `RouteError::envelope()` (diagnóstico). O handler não monta JSON
paralelo ao contrato.

## Status canônicos

| Situação | Status |
|---|---|
| corpo acima do orçamento (`BodyTooLarge`) | `413` |
| mídia não suportada | `415` |
| sintaxe inválida de corpo/query | `400` |
| não autenticado | `401` com `WWW-Authenticate` |
| origem/CSRF/permissão/step-up | `403` |
| path/operação desconhecida | `404` |
| método não permitido | `405` com `Allow` |
| confirmação de efeito pendente | `409` |
| pré-condição (`If-Match`, `If-Unmodified-Since`) | `412` |
| limite de taxa/concorrência/timeout | `429` |
| requisição cedo demais / 0-RTT insegura | `425` |

## Regras de composição

- `code` é estável e legível por máquina; `message` não inclui segredo, token de capability,
  nome de arquivo do cliente sem sanitização nem conteúdo de corpo.
- `retryable` só é verdadeiro quando a política declarou `Retry-After` ou a condição é
  transitória; `BodyTooLarge` nunca é `retryable`.
- Erros de uma rota herdam o `Referrer-Policy` e o `CORP` declarados nela; o baseline global de
  segurança continua aplicado.
- Com `HANDLER_CACHE`, erro ou redirect força `Cache-Control: no-store` (exceto `304` de
  revalidação); um arquivo rejeitado pelo antivírus não pode herdar cache público.
- Em conteúdo de usuário, bytes fora da allowlist ou tipo ativo (HTML/SVG/JS) viram
  `415`/`UnsupportedMediaType`, nunca queda silenciosa para `text/html` ou `inline`.
