# Uso do `router-auy`

O guia operacional canônico é [`USAGE.md`](../../USAGE.md), na raiz do repositório. Ele cobre
instalação, superfície v2, path fechado, configuração por `with:`, middleware, entrada e saída
declaradas, invariantes, cache de assets versionados e verificação.

Complementos neste diretório e em `docs/`:

- [`../adr/`](../adr/) — decisões 0001 a 0016: 0004 a 0007 cobrem a superfície `0.2.0`, 0014 o cache de assets versionado, 0015 o corpo em stream com decoder extensível e 0016 a superfície de consumo sem `axum`.
- [`../ops/README.md`](../ops/README.md) — empacotamento, ensaio de publicação e owners.
- [`../evidence/README.md`](../evidence/README.md) — o que foi medido e o que ficou `not_run`.
- [`../README.md`](../README.md) — mapa geral da documentação.

Não duplique receitas aqui: `USAGE.md` é o dono do texto de uso e `MODULE.md` vence em conflito.
