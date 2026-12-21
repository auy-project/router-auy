# 0013 — CSP inline sob demanda

**Status:** aceita para `router-auy` `0.2.0`. Supersede a escolha de `PORTAL_CSP` da [ADR 0011](0011-csp-para-scripts-locais-com-sri.md); os presets `STRICT` e `STATIC` permanecem.

## Gatilho

O console do `fire-test` continuou bloqueando `https://www.vlibras.gov.br/app/vlibras-plugin.js` com `script-src-elem`. O script é injetado por código inline cujo hash muda com frequência. Manter hash por build exigiria reescrever `integrity.json` e o HTML selado a cada alteração, e um hash adicionado à CSP não cobre a próxima versão do script.

## Pedido

Existir um modo explícito para operações cujo HTML precisa de script inline variável, sem transformar `unsafe-inline` em default do crate.

## População afetada

Páginas com widgets de terceiros injetados por script inline e cujo conteúdo não pode ser fixado por hash estável. HTML gerado por handler continua em `STRICT`; HTML selado com SRI e scripts locais continua em `STATIC`.

## Oráculo

**Derivado** da regra CSP3 de que `'unsafe-inline'` é ignorado em `script-src` quando a lista contém nonce ou hash. Portanto, um modo que realmente permita inline precisa remover essas fontes da diretiva; apenas acrescentar a palavra-chave a `STRICT`/`STATIC` não funciona.

## Contraexemplo

Adicionar `'unsafe-inline'` a `script-src` mantendo `'nonce-{nonce}'` e `'sha256-...'`: o console continua bloqueando o script. Outro contraexemplo é emitir `unsafe-inline` globalmente: qualquer HTML gerado pelo adaptador perderia a proteção por nonce.

## Alternativa real

Atualizar o hash do script inline em cada build e regenerar o documento selado. Rejeitada: o conteúdo muda fora do controle do crate e a representação imutável deixaria de ser estável. Também foi rejeitado exigir nonce em todo `<script src>` de terceiros: isso muda os bytes do documento e quebra SRI/ETag.

## Escolha

- Novo preset [`Csp::INLINE`](../../crates/router-auy/src/contract/csp.rs): `script-src 'self' 'unsafe-inline'` e `style-src 'self' 'unsafe-inline'`, sem nonce nem hash em `script-src`; as demais diretivas permanecem fechadas.
- Nova forma da opção `#[route(..., csp = inline)]`, listada em `ROUTE_OPTIONS`. `strict` e `same_origin` não mudam.
- O caminho `csp = CAMINHO` continua disponível para acrescentar origens explícitas. No `fire-test`, `PORTAL_CSP` declara `'unsafe-inline'`, `https://www.vlibras.gov.br` e `https://cdn.jsdelivr.net` em `script-src` e `img-src`, sem nonce/hash de script, além de `manifest-src 'self'`.
- Nova rota `/lab/csp-inline` usa `csp = inline` para provar a opção ponta a ponta.

## Consequência

- API aditiva: `Csp::INLINE` e o valor `inline` de `csp`; nenhuma assinatura existente mudou.
- Testes: `inline_csp_allows_inline_scripts_without_nonce_or_hash`, `parses_inline_csp_option` e verificação no navegador do console do portal.
- `USAGE`, `SKILL`, `MODULE`, `CHANGELOG`, `docs/README` e a norma global registram a opção; `llms*` são derivados e seguem a fonte quando regenerados.
- Segurança: a operação que opta abre mão da proteção de nonce/hash para script inline. A decisão é por rota, nunca global; `'self'` e `default-src 'none'` continuam valendo.

## Não provado

Que todos os navegadores aplicam a precedência de nonce/hash sobre `unsafe-inline` da mesma forma. O teste foi feito no Chromium do harness. O plugin VLibras pode falhar por rede; o que se verifica aqui é a ausência de bloqueio por CSP.

## Gatilho de reavaliação

Script de terceiro passar a publicar hash estável, exigência de remover `unsafe-inline`, ou necessidade de suportar navegador com comportamento diferente de CSP3.
