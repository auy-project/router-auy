# Uso do `router-auy`

O guia operacional é [`USAGE.md`](../../USAGE.md), na raiz do repositório. Ele cobre instalação,
superfície v2, path fechado, configuração por `with:`, middleware, entrada/saída declaradas,
invariantes, cache de assets versionados e verificação. Em conflito, vence [`MODULE.md`](../../MODULE.md)
e o rustdoc.

## Guias por tarefa

| Guia | Conteúdo |
|---|---|
| [`USAGE.md`](../../USAGE.md) | fluxo principal: rota, `Ctx`, política, assets, stream, multipart e storage em resumo |
| [`storage.md`](storage.md) | upload por capability, stream e orçamento, antivírus na fronteira certa, condicional/range, `Untrusted`/`serve_untrusted_stream`, cache `?v=`, CORS/referrer/CORP e checklist de integração |
| [`agents.md`](agents.md) | `Surface`, tools, formulários WebMCP e eventos AG-UI derivados do mesmo registry |
| [`errors.md`](errors.md) | envelope HTTP, `RouteError`, status canônicos e redação de diagnóstico |

## Decisões e operação

- [`../adr/`](../adr/) — decisões 0001 a 0019; 0004 a 0007 cobrem a superfície `0.2.0`, 0014 o
  cache de assets versionado, 0015 o corpo em stream com decoder extensível, 0016 a superfície de
  consumo sem `axum`, 0017 a superfície de storage/capabilities, CORS allowlist e `BodyStream`
  com orçamento de bytes e 0018 autorização assíncrona, grant contextual e cookies de auth e 0019 origem com dono, erro de domínio e CSRF stateless.
- [`../ops/README.md`](../ops/README.md) — empacotamento, tag, publicação e owners.
- [`../evidence/README.md`](../evidence/README.md) — o que foi medido e o que ficou `not_run`.
- [`../README.md`](../README.md) — mapa geral da documentação.

Não duplique receitas aqui: `USAGE.md` é o dono do texto de uso, os guias acima aprofundam uma
tarefa e `MODULE.md` fecha o contrato.
