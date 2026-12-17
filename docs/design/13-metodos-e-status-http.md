# Métodos HTTP, status e propriedades: fronteira e lacunas

> Estado: **P0 e P1 implementados** (`MethodProperties`, `OPTIONS` automático com `Allow` completo
> e preflight, redirects tipados, `_method` opt-in, `WWW-Authenticate`, `Retry-After` da política).
> `103 Early Hints` segue sem suporte no axum 0.8.9. O contrato normativo continua em
> [`../../MODULE.md`](../../MODULE.md). Este documento aplica ao AUY o catálogo de status do MDN e
> as listas de status/métodos para webapp, mas não é um backlog de “implementar todos os códigos”.
> Status é vocabulário HTTP; só entra no crate o que tem dono, gatilho e teste.

## 1. Três perguntas que não se confundem

| Pergunta | Quem responde | Exemplo |
|---|---|---|
| O servidor sabe processar o método? | `router-auy`/`axum` | `TRACE` e `CONNECT` são recusados no boot |
| A rota aceita o método? | registro fechado da operação | `POST` em rota `GET` → `405` + `Allow` |
| O que o método promete a clientes, caches e retries? | propriedade semântica | `safe`, `idempotent`, `cacheable` |

O erro comum é tratar as três como uma só. O AUY já separa a primeira da segunda; a terceira ainda
está espalhada em `matches!`.

## 2. Donos no AUY

| Camada | Decide |
|---|---|
| `router-auy` | matching, `405`/`Allow`, `HEAD`/`OPTIONS`, redirecionamento, `304`/`412`, limites de corpo, headers de resposta |
| `template-auy` | metadado de operação e ação (`Action`, `PartialId`, `Swap`); nunca status HTTP |
| `html-auy` | forma do formulário (incluindo `_method` tipado) e semântica do elemento |
| root `auy` | registro de operações, vocabulário e identidade |
| `auth-auy`, `db-auy`, `log-auy` | `401`/`403`, estado de negócio, observabilidade |
| Caddy | TLS, HSTS, compressão, limites de URI/header e respostas de gateway |

## 3. Cobertura atual

| Item | Estado | Evidência |
|---|---|---|
| Registro fechado de operações e métodos | existe | `MODULE.md` (`route.registry.closed`); `src/adapter.rs:702-751` |
| `HEAD` derivado de `GET` | existe, testado | `src/adapter.rs:461-462`; `route.head.equivalent` |
| `405` com `Allow`, incluindo `HEAD` junto de `GET` | existe | `src/adapter.rs:740-751`, `:958-968` |
| `TRACE`/`CONNECT` recusados | existe, no boot | `src/adapter.rs:668-671` |
| `304` condicional antes do handler | existe, testado | `src/adapter.rs:1083-1090`; `route.conditional.before_use_case` |
| `412`, `206`, `416` em assets condicionais | existe | `src/adapter.rs:1083-1119` |
| `401`/`403` | existe via `Authorizer` | `src/error.rs:149-157` |
| `429` com `Retry-After` | existe | `src/adapter.rs:183-191` |
| `500` estruturado | existe | `src/error.rs`; `ErrorEnvelope` |
| `ETag`, `Vary`, CSP, cache | existe | `route.headers.canonical`; `src/policy.rs` |

Conclusão: o núcleo do Tier 1 recomendado já está coberto. O que falta é fechar costuras entre
método, formulário, `Allow` e redirecionamento.

## 4. Lacunas e decisões

### 4.1 `_method` de formulário

`html-auy` emite `<form method="post">` mais `_method=put|patch|delete`
(`html-auy/crates/html-auy/src/form.rs:30-39,213`). O `router-auy` não lê esse campo. A matriz de
integração já registra o buraco: “POST + `_method=put` não chega à rota PUT”
(`docs/integration/00-matriz.md:27`).

**Recomendação:** não interpretar `_method` por padrão. A rota de formulário é `POST`; a ação é
distinguida por `OperationId` e pelo sub-recurso. Se o projeto quiser semântica REST em formulário,
o override entra como política **opt-in por rota**, só em
`application/x-www-form-urlencoded`/`multipart/form-data`, só para `PUT`/`PATCH`/`DELETE`, nunca
para `GET`/`HEAD`/`OPTIONS`/`TRACE`/`CONNECT`, com CSRF e origem checados sobre o método efetivo e
`Allow` refletindo o que foi aceito.

Não implementar override global e silencioso: é a origem clássica de bypass de método.

### 4.2 `OPTIONS` automático e `Allow` completo

Hoje só existe `405` com `Allow`; não existe `OPTIONS` automático. `Allow` lista apenas métodos
registrados, e `OPTIONS` só aparece se for registrado.

**Recomendação:** se a rota não declara `OPTIONS`, responder `204` sem corpo com `Allow`
(incluindo `OPTIONS` e `HEAD` quando houver `GET`). Headers CORS só com `OriginPolicy`
configurada. Rota `OPTIONS` explícita vence o default. O mesmo conjunto deve aparecer no `405`.

### 4.3 Redirecionamentos tipados

Não há helper de redirecionamento. O template diz que mutação sem partial responde “página inteira
ou `303`” (`template-auy/crates/template-auy/src/interaction.rs:35`), mas o `303` não é decidido em
lugar nenhum.

**Recomendação:** tipo fechado no router, com `Location` sempre derivado de `RouteSpec`/`Href`
interno, nunca string livre:

| Caso | Código | Regra |
|---|---|---|
| Pós-mutação de formulário (PRG) | `303` | padrão para página inteira após `POST` mutante |
| Normalização canônica de path | `308` | preserva método; `301` só se a reescrita para `GET` for intencional |
| Redirecionamento temporário | `307` | preserva método |
| Redirecionamento legado de `GET` | `302`/`301` | só quando a perda de método for aceita |

### 4.4 Propriedades de método em uma única fonte

`src/registry.rs:126` considera `GET|HEAD|OPTIONS` seguros, mas o `Guard` em
`src/adapter.rs:783` só considera `GET|HEAD`. Uma rota `OPTIONS` explícita seria tratada como
insegura para origem/CSRF.

**Recomendação:** classificação única, exaustiva e testada:

| Método | Safe | Idempotente | Cacheável |
|---|---|---|---|
| `GET`, `HEAD` | sim | sim | sim |
| `OPTIONS` | sim | sim | não por padrão |
| `TRACE` | sim (mas proibido) | sim | não |
| `PUT`, `DELETE` | não | sim | não |
| `POST` | não | não | só com freshness explícita |
| `PATCH` | não | não por padrão | não |
| `CONNECT` | não | não | não |

Isso alimenta CSRF, `304`, retry e policy sem `matches!` espalhado.

### 4.5 `401` sem `WWW-Authenticate`

O AUY responde `401` (`src/error.rs:153`), mas não emite o challenge exigido pelo HTTP.
**Recomendação:** `Authorizer` ou configuração de `auth-auy` fornece o valor; o router só escreve.
Não hardcodar `Basic`/`Bearer`.

### 4.6 `405` versus `501`

- `405` + `Allow` para método conhecido e não permitido na rota, inclusive `TRACE`/`CONNECT` se
  chegarem em runtime.
- `501` apenas para método que o servidor não reconhece/implementa de forma alguma.
- Como `TRACE`/`CONNECT` são recusados no boot, o runtime não precisa de handler para eles.

Evitar `500` para método não suportado na construção do app: hoje `MethodFilter::try_from` falha
com `PolicyMismatch` (`src/adapter.rs:454-457`), o que é erro de manifesto, não resposta HTTP.

### 4.7 Condicionais em mutação (`If-Match`/`412`)

`If-None-Match` já é resolvido antes do caso de uso. `If-Match` depende do estado atual do
recurso, que o router não conhece; `412` de concorrência otimista é da aplicação/ledger de efeito.
O router deve apenas não engolir o header e mapear `RouteError::PreconditionFailed` de forma
consistente.

### 4.8 `Retry-After` configurável

O `429` usa `Retry-After: 1` fixo (`src/adapter.rs:189`). O valor deve vir da política do
`RateLimiter`, como os demais metadados. O mesmo vale para um eventual `503`.

### 4.9 Códigos de aplicação e de transporte

| Código | Dono | Ação |
|---|---|---|
| `201`, `204`, `409`, `410`, `415`, `422`, `406` | aplicação | usar `Project`/`EffectDecision`; nada a acrescentar no router |
| `413`, `414`, `431` | Caddy/middleware | configurar limites; não é registro de rota |
| `502`, `503`, `504` | gateway/CDN | Caddy/edge; `503` pode ter `Retry-After` |
| `103`, `100`, `101` | hyper/Caddy/edge | fora do contrato do router agora |
| WebDAV (`207`, `208`, `226`, `423`, `424`, `507`, `508`) | ninguém | não implementar |
| `418` | ver [`14-teapot-418.md`](14-teapot-418.md) | piada opt-in, especificada à parte |
| `102`, `305`, `306` | ninguém | não implementar |

## 5. Não implementar

- `CONNECT` como túnel: é proxy, não roteador de aplicação.
- `TRACE`: risco de Cross-Site Tracing; já recusado.
- WebDAV e métodos customizados: sem produto que os exija.
- `GET` com corpo.
- `X-HTTP-Method-Override`: o `_method` tipado já existe; dois mecanismos seria pior.
- Catch-all de SPA: o AUY é SSR; rota desconhecida deve ser `404`, não shell com `200`.

## 6. Ordem e testes

1. **P0** — decidir e testar `_method`; `OPTIONS` automático + `Allow`; redirecionamentos
   `303/307/308` tipados.
2. **P1** — classificação única de métodos (incluindo o caso `OPTIONS`); `WWW-Authenticate` no
   `401`; `Retry-After` configurável.
3. **P2** — `103 Early Hints`, `100-continue`, upgrade `101`, se o domínio pedir.

A matriz mínima de teste, por rota registrada com método `M`:

| Entrada | Esperado |
|---|---|
| requisição `M` | chega ao handler |
| outro método conhecido | `405` + `Allow` exato |
| `HEAD` em rota `GET` | mesmo status e headers, corpo vazio |
| `OPTIONS` quando automático | `204` + `Allow`, sem corpo |
| `_method` (se adotado) | casa o método declarado só sob a política; CSRF do método efetivo |
| redirecionamento | código e `Location` da política; método preservado ou trocado conforme declarado |

## 7. Critério de aceitação

Nenhum status ou método novo sem dono, gatilho e teste; `Allow` sempre derivado do registro;
`HEAD`/`OPTIONS` automáticos sem segundo handler; `TRACE`/`CONNECT` sem rota; propriedades de
método em uma única fonte; nenhum código de aplicação virando contrato do router.
