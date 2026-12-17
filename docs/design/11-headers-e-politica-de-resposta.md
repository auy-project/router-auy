# Headers HTTP: política da origem e entrega com Caddy

> Estado: parte é contrato enforced (CSP, `Referrer-Policy`, `X-Content-Type-Options`,
> `frame-ancestors`, `ETag`, `Cache-Control`, `Vary`, cookie, CORS, `OPTIONS`/preflight, e o
> invariante `headers.single_writer` com teste); o Caddyfile é proposta de implantação.
> **Caddy é o proxy reverso oficial do projeto** (decisão de implantação, não deste crate), então a
> divisão origem/edge aqui é escrita para ele. O contrato normativo é [`../../MODULE.md`](../../MODULE.md).

## 1. Princípio: um header, um escritor

```text
template-auy  declara metadado (CacheClass, ETag, VaryKey, CspPlan)
      │
router-auy    deriva e escreve headers da RESPOSTA (CSP, cache, validadores, cookie, CORS)
      │
Caddy         termina TLS, HTTP/3, HSTS, headers globais, compressão, access log
      │
CDN (opcional)  cache compartilhado, purge por tag, 103 Early Hints
```

Nenhum header tem dois escritores. O Caddy não reescreve o que a origem derivou; a origem não
escreve o que depende de TLS ou de topologia.

## 2. Quem escreve o quê

| Header | Dono | Camada | Observação |
|---|---|---|---|
| `Content-Security-Policy` | `router-auy` | origem | `Csp::STRICT` + nonce + `frame-ancestors` de `OriginPolicy::exposed` |
| `X-Content-Type-Options: nosniff` | `router-auy` | origem | invariante `route.headers.canonical` |
| `Referrer-Policy` | `router-auy` | origem | `strict-origin-when-cross-origin`; override por manifesto |
| `ETag`, `304`, `If-None-Match` | `router-auy` | origem | `route.conditional.before_use_case` |
| `Cache-Control` | `router-auy` | origem | de `CachePlan`; `no-store` em erro/autenticado |
| `Vary` | `router-auy` | origem | de `VaryKey` fechado |
| `Set-Cookie` | `router-auy` | origem | só cookie declarado em `CookiePolicy` |
| `Access-Control-*` | `router-auy` | origem | allowlist de `OriginPolicy`, `Vary: Origin` |
| `Strict-Transport-Security` | **Caddy** | edge | exige TLS; `preload` só com ADR |
| `Alt-Svc` | **Caddy** | edge | HTTP/3 automático |
| `Server` | **Caddy** | edge | Caddy envia `Caddy` sem versão; `header -Server` remove |
| `Content-Encoding` | **uma** camada | origem ou Caddy | nunca comprimir duas vezes |
| `Permissions-Policy`, COOP, CORP | candidato | origem ou Caddy | exige ADR antes de default |
| `CDN-Cache-Control`, `Cache-Tag`, 103 | CDN à frente | edge | Caddy sozinho não cacheia |
| `Age` | CDN | edge | diagnóstico |

`X-Frame-Options` não é emitido quando há allowlist de origens: contradiria `frame-ancestors`
(`src/policy.rs`).

## 3. Caddyfile de referência (proposta)

Validar com `caddy validate --config Caddyfile` antes de commitar; este ambiente não tem Caddy
instalado.

```caddyfile
example.com {
	encode zstd gzip

	header {
		Strict-Transport-Security "max-age=31536000; includeSubDomains"
		-Server
	}

	reverse_proxy 127.0.0.1:8080 {
		trusted_proxies static private_ranges
		flush_interval -1
	}

	log {
		output file /var/log/caddy/access.log
		format json
	}
}
```

- `encode`: o Caddy comprime. Se a origem já servir variantes pré-computadas, desligue a compressão
  no transport (`compression off` ou remova `Accept-Encoding`) em vez de comprimir duas vezes.
- `header -Server`: o Caddy não expõe versão; remover é higiene, não segurança.
- `trusted_proxies`: sem isso, o IP do cliente vem de `X-Forwarded-For` não confiável.
  `private_ranges` só é correto se o proxy imediato estiver em rede privada.
- `flush_interval -1`: evita buffering que anula streaming e SSE.
- HSTS: nunca na origem. `preload` inclui o domínio numa lista fixa dos navegadores e a remoção é
  lenta; exige ADR e controle de todos os subdomínios.
- O Caddy redireciona HTTP para HTTPS e negocia HTTP/3 sozinho; não repita isso na origem.

## 4. Ressalvas específicas do Caddy

1. **`reverse_proxy` preserva `Host`** e acrescenta `X-Forwarded-For`, `X-Forwarded-Proto` e
   `X-Forwarded-Host`. A origem só pode confiar neles com `trusted_proxies` correto; caso
   contrário, são hint, nunca identidade.
2. **Caddy não é cache.** Não há cache HTTP embutido: `s-maxage`, `CDN-Cache-Control` e
   `Cache-Tag` são inertes sem CDN à frente ou plugin de cache. Não otimize para hit ratio que não
   existe.
3. **`Vary` pertence a uma camada.** Se o Caddy comprime, ele gerencia `Accept-Encoding`; a origem
   não deve duplicar a dimensão. Se a origem serve variantes, o Caddy não deve recomprimir.
4. **Headers globais no Caddy, headers de resposta na origem.** HSTS, Permissions-Policy e afins
   podem ser default-if-absent no Caddy; CSP e cache nunca.
5. **Access log do Caddy é a fonte de observabilidade.** JSON por `http.log.access`; alimenta o
   `log-auy`. Não duplicar logging de acesso na origem.
6. **Plugins mudam a superfície.** `transform-encoder`, cache, rate-limit e afins só existem com
   build customizado; nada no contrato pode depender deles sem declaração.
7. **`103 Early Hints` não é default.** Depende de CDN/plugin; não prometer.

## 5. Invariantes candidatos

| Candidato | Regra | Teste |
|---|---|---|
| `headers.single_writer` | Cada header de resposta tem exatamente um escritor declarado | `no_header_is_written_twice` |
| `caddy.no_policy_override` | Caddy não sobrescreve CSP nem `Cache-Control` da origem | `caddyfile_preserves_origin_policy` |
| `compression.single_layer` | Compressão só na origem ou só no Caddy | `single_content_encoding` |
| `forwarded.trusted_only` | `X-Forwarded-*` só é autoridade com `trusted_proxies` declarado | `untrusted_forwarded_is_ignored` |
| `hsts.edge_only` | `Strict-Transport-Security` não aparece na origem | `origin_never_sets_hsts` |

## 6. Não fazer

- Não reescrever CSP, `Vary` ou `Cache-Control` no Caddy depois da origem.
- Não assinar `s-maxage` como se o Caddy cacheasse.
- Não emitir HSTS na origem nem `preload` sem compromisso de subdomínio.
- Não confiar em `X-Forwarded-*` que o Caddy não validou.
- Não tratar `Server`/`X-Powered-By` como controle de segurança.
- Não comprimir na origem e no edge.

## 7. Critério de aceitação

Cada header tem um escritor na tabela; Caddyfile validado com `caddy validate`; nenhuma política
duplicada entre origem e Caddy; compressão em uma camada; `trusted_proxies` coerente com a
topologia; HSTS só no edge; access log JSON único.
