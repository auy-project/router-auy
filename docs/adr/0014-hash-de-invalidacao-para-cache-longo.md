# 0014 — Hash de invalidação para cache longo

**Status:** aceita para `router-auy` `0.2.0`.

## Gatilho

Assets eram servidos com `Cache-Control: public, max-age=31536000, immutable` mesmo quando a URL não trazia versão. Pior: a primeira correção silenciosamente trocava o cache para revalidável quando a versão faltava. Isso esconde o erro do consumidor em vez de impedi-lo.

## Invariante

Sem `AssetVersion`, o cache público para em 86400 s. Com hash canônico gerado pelo router, o router permite o preset típico de 1 ano imutável (`public, max-age=31536000, immutable`). O valor do hash é o prefixo de 12 hexadecimais — a mesma origem usada para `ETag` e `Repr-Digest`.

A URL do asset precisa trazer `?v=<AssetVersion>` exatamente igual à versão calculada. `?v=` ausente, curto, com outro valor ou com timestamp não serve o asset (`404`): não há downgrade silencioso.

## Responsabilidade

O `router-auy` calcula o hash. `AssetVersion::from_bytes(&bytes)` é a API canônica para build/boot, e `Asset::new` reutiliza o mesmo digest, sem segundo hash. `Asset::version()` e `Asset::versioned_url()` entregam o valor e a URL pronta ao consumidor. O consumidor nunca escreve o hash à mão e nunca escolhe algoritmo próprio.

## Escolha

- `CachePlan` tem campos `pub(crate)`. O consumidor só declara cache via construtores.
- `CachePlan::public` aceita no máximo 86400 s; `CachePlan::asset(AssetVersion)` é o preset de 1 ano imutável; `CachePlan::versioned(duration, AssetVersion)` cobre outros prazos longos com revalidação.
- `#[route(cache = public(segundos, "v"))]` recusa `segundos > 86400` na expansão da macro; a macro não emite cache longo. O caminho executável é o asset montado, com a URL gerada por `Asset::versioned_url()`. `CachePlan::versioned`/`asset` são construtores fechados para planos manuais, não uma porta da macro: `RouteSpec::CACHE` é const e `AssetVersion::from_bytes` não é const.
- `AssetVersion` é um `[u8; 12]` hexadecimal, `Copy`, sem alocação na comparação e sem `unsafe`. A formatação da URL substitui qualquer `v=` anterior.
- `asset_cache(asset, uri)` só libera `ASSET_CACHE` quando a query casa com `asset.version()`. Caso contrário, `serve_asset` devolve `404`.

## Consequência

- Casos `trybuild` provam três falhas de compilação: prazo longo em `public`, struct literal com campos privados e macro com prazo longo.
- `AssetVersion::from_bytes`, `Asset::version()` e `Asset::versioned_url()` entram na superfície pública.
- O `fire-test` gera todas as URLs locais de `site/index.html` com `AssetVersion::from_bytes` no binário `assemble`; o `preload` é verificado contra a versão do CSS pelo teste `preload_uses_the_canonical_asset_version`.
- Invariante registrado em `MODULE.md`, `USAGE.md`, `CHANGELOG.md` e `project-guidelines/docs/17-hash-de-invalidacao-para-cache-longo.md`.

## Oráculo

**Derivado** da semântica de `immutable` (RFC 8246): o cliente não revalida durante o prazo, logo a identidade da representação precisa estar na URL. Um tipo que só pode nascer do digest do conteúdo torna a violação um erro de compilação, não uma política runtime.

## Contraexemplo

`?v=1796164208` ou `?v=3`: muda sem relação com o conteúdo. `CachePlan { immutable: true, .. }` escrito pelo consumidor: compilava e burlava a regra; hoje os campos são `pub(crate)` e a declaração não compila. Confiar apenas no `ETag`: com `immutable`, o cliente nunca pergunta se ele mudou.

## Alternativa real

Manter o fallback revalidável. Rejeitada: ele transforma um erro de declaração em comportamento aceito e o consumidor não descobre que a URL está errada. Também foi rejeitado exigir hash completo na URL: alonga o HTML sem ganho operacional.

## Não provado

Comportamento de proxies intermediários que ignoram query string ao formar chave de cache. O contrato vale para o navegador e para caches que respeitam a URL completa.

## Gatilho de reavaliação

Mudança no algoritmo de digest do `Asset`, necessidade de CDN que descarte query string, ou evidência de colisão do prefixo de 12 hex na população real.
