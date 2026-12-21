# 0011 — CSP para scripts locais com SRI

**Status:** aceita para `router-auy` `0.2.0`; a escolha de `PORTAL_CSP` foi supersedida pela [ADR 0013](0013-csp-inline-sob-demanda.md). Os presets permanecem válidos.

## Gatilho

O `fire-test` servia `index.html` com `Csp::STRICT`: `script-src 'nonce-...' 'strict-dynamic'`. O
documento é selado por hash, então seus `<script src>` não recebem nonce por requisição. Firefox
bloqueou todos os scripts — inclusive jQuery, Bootstrap, `portal-init.js`, `homepage-lotep-v2.js`
e os scripts extraídos para `/fire-test/inline/*.js` — com `script-src-elem`. O presets de nonce
estava correto para HTML gerado no handler, mas errado para HTML imutável com SRI.

## Pedido

Manter CSP estrita para documentos dinâmicos e permitir scripts locais verificados por SRI em
documentos selados, sem exigir nonce que mudaria o hash da representação.

## População afetada

Portais e páginas estáticas servidas como `Asset` com `HANDLER_CACHE`, cujos scripts vêm do mesmo
manifesto e carregam `integrity`. Nenhuma mudança para HTML gerado por handler, que continua com
nonce e `strict-dynamic`.

## Oráculo

**Derivado** da regra de CSP3 de que `strict-dynamic` ignora `'self'` e `'unsafe-inline'` quando há
nonce, e da observação direta do console do Firefox. Não é teste de interoperabilidade com todos
os navegadores.

## Contraexemplo

Gerar nonce por requisição e injetá-lo em todos os `<script src>` do `index.html`: o ETag, o
`Repr-Digest` e o cache deixam de descrever os bytes servidos. Outro contraexemplo é adicionar
`'unsafe-inline'`, que permitiria script arbitrário sem SRI.

## Alternativa real

Manter `strict-dynamic` e exigir que todo consumidor reescreva o HTML por requisição para injetar
nonce. Rejeitada: quebra a identidade do asset e transforma um documento imutável em resposta
variável.

## Escolha

- Novo preset `Csp::STATIC`: `script-src 'self' 'nonce-{nonce}'` sem `strict-dynamic`; o nonce
  permanece para script inline eventual do handler, e `'self'` cobre os scripts externos locais.
  `style-src 'self' 'unsafe-inline'` cobre atributos `style` escritos por scripts legados.
- Nova opção `#[route(..., csp = strict|same_origin|CAMINHO)]`. `strict` continua sendo o default;
  `same_origin` emite `Csp::STATIC`; um caminho resolve uma constante `Csp` definida pelo
  consumidor.
- `/` e `/{page}` do `fire-test` usam `PORTAL_CSP`, declarada no módulo do site: o preset estático
  mais o hash do `eval` legado do jQuery. Rotas com HTML gerado por nonce, como `/lab/csp`,
  permanecem em `strict`.
- A versão de `tracker.js` em `index.html` passou de `1796164208` para `1796164209` para romper
  cache com conteúdo antigo; `integrity.json` foi recalculado. O conteúdo do JS e seu SRI não
  mudaram.

## Consequência

- Nomes públicos novos: `Csp::STATIC`, a opção `csp` da macro e o caminho para `Csp` customizado,
  listados em `ROUTE_OPTIONS`.
- `ROUTE_OPTIONS`, trybuild de diagnóstico, `USAGE`, `SKILL`, `MODULE`, `llms*`, `CHANGELOG` e
  esta ADR documentam a opção.
- Testes: `static_csp_allows_same_origin_scripts_without_strict_dynamic`,
  `accepts_custom_csp_path`, `parses_response_policy_options`,
  `emits_response_policy_constants` e `home_keeps_identity_and_answers_304`.
- Verificação no navegador: todos os `<script>` locais responderam `200`, o `tracker.js` com a
  nova versão passou no SRI e o console não registrou violação de CSP.

## Não provado

Comportamento em navegadores que não suportam `upgrade-insecure-requests` ou que tratam
`script-src-elem` de forma diversa. Não foi executado teste com scripts de terceiros.

## Gatilho de reavaliação

Script local sem SRI; necessidade de carregar script de origem externa; ou exigência de
`strict-dynamic` para scripts criados dinamicamente fora da origem canônica.
