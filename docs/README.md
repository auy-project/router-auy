# router-auy — índice da documentação

`router-auy` `0.2.1` ainda não foi publicada (a quebra com `0.1.0` veio em `0.2.0`). A
autoridade é o [`MODULE.md`](../MODULE.md); o gate local é [`tools/verify.sh`](../tools/verify.sh).
`--strict` encerra `false` enquanto houver `not_run`: não é selo de pronto.

| Arquivo | O que contém |
|---|---|
| [`MODULE.md`](../MODULE.md) | Contrato, invariantes, comandos e estado de publicação |
| [`USAGE.md`](../USAGE.md) | Guia de uso da superfície v2 |
| [`SKILL.md`](../SKILL.md) | Skill autoral para agentes; nunca normativa |
| [`llms.txt`](../llms.txt) e [`llms-full.txt`](../llms-full.txt) | Índice e contexto para modelos |
| [`CHANGELOG.md`](../CHANGELOG.md) | Histórico em ordem SemVer |
| [`adr/`](adr/) | Decisões [0001](adr/0001-telemetria-via-commons-auy.md) a [0016](adr/0016-superficie-de-consumo-sem-axum.md), incluindo 0004 (superfície v2), 0005 (path `:id`), 0006 (hardening), 0007 (entrada/saída), 0008 (política de resposta na macro), 0009 (proxy, CORS, digest e headers do consumidor), 0010 (documentos selados em `HANDLER_CACHE`), 0011 (CSP para scripts locais com SRI), 0012 (teto de 500 linhas por arquivo), 0013 (CSP inline sob demanda), 0014 (hash de invalidação para cache longo), 0015 (corpo em stream e decoder extensível) e 0016 (superfície de consumo sem `axum`) |
| [`usage/README.md`](usage/README.md) | Ponte para o guia de uso e complementos |
| [`ops/README.md`](ops/README.md) | Verificar, empacotar, ensaiar, publicar, taguear e owners |
| [`evidence/README.md`](evidence/README.md) | O que é medido, o que não é, dono e próximo comando |
| [`design/`](design/) | Rascunhos históricos de desenho; não são contrato |
| [`implementation/`](implementation/) e [`integration/`](integration/) | Planos e matriz históricos; não substituem os invariantes |
| [`ref/`](ref/) | Leitura de terceiros, nunca normativa |

Documentos de `design/`, `implementation/`, `integration/` e `ref/` ficam fora do pacote
publicado e são mantidos apenas como registro do workspace.
