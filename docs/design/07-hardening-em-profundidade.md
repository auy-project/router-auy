# router-auy — hardening em profundidade

> **Status: rascunho de desenho, não é contrato.** Norma: `MODULE.md` e `../AIOA-thesis/`.
> Continua [`04-tres-frentes-e-fire-test.md`](04-tres-frentes-e-fire-test.md) §2 e §3 e
> [`05-dez-pontos-e-web-vitals.md`](05-dez-pontos-e-web-vitals.md); não os substitui.
> Fontes do framework: [`../FRAMEWORK/docs/design/03-cdn-e-edge.md`](../../FRAMEWORK/docs/design/03-cdn-e-edge.md),
> [`05-desempenho-e-resiliencia.md`](../../FRAMEWORK/docs/design/05-desempenho-e-resiliencia.md),
> [`06-webmcp-e-mcp.md`](../../FRAMEWORK/docs/design/06-webmcp-e-mcp.md).
> Prova de consumo: [`../fire-test/`](../../fire-test/README.md).

## 0. Veredito

O `router-auy` **não é um WAF** e não deve tentar ser. Ele é o ponto onde a política já declarada se
torna decisão e projeção. "Ativo por padrão" significa quatro coisas, nesta ordem:

1. **Defaults seguros compilados**: cookie de sessão com prefixo `__Host-`, `SameSite`, `nosniff`,
   CSP estrita em HTML, `no-store` em resposta autenticada, CORS fechado.
2. **Boot que recusa manifesto inseguro**: combinação perigosa não sobe, em vez de virar aviso.
3. **Rejeição cedo no request**: framing ambíguo, origem fora da allowlist, CSRF inválido e IP fora
   da política são negados antes de qualquer trabalho, com erro genérico.
4. **Aplicação por classe de rota**: CSRF só onde há cookie e mutação; CSP só em HTML; CORP em asset
   embutível; política de IP em superfície administrativa. Não é um stack de middleware cego.

O que não é default: política de negócio. O router não decide quem pode fazer o quê; ele garante que
a decisão de `auth-auy` aconteça antes do trabalho e que a projeção não vaze o resultado.

## 1. Fronteira: quem possui cada controle

| Controle | Dono | O que o `router-auy` faz |
|---|---|---|
| TLS, HSTS, `Alt-Svc`, 0-RTT | edge / deploy | exige origem TLS; trata `remote_ip` de 0-RTT como hint, nunca identidade |
| Framing, tamanho, timeout, método | router | rejeita request ambíguo ou acima do limite antes do match |
| Origem, CORS, `Vary` | router | allowlist derivada do manifesto; nunca do request |
| Sessão, CSRF, IP policy, rate limit | `auth-auy` decide, router aplica | orquestra a decisão antes do work |
| Autorização | `auth-auy` | uma `Decision`; sem autoridade ambiente |
| Validação de entrada | `input-auy` + módulo | antes do caso de uso |
| Escaping e nonce | `html-auy` | projeta o header; não interpreta HTML |
| Headers, cookies, cache | router | conjunto canônico de `MODULE.md` |
| WAF, anti-DDoS, bot, reputação de IP | infraestrutura / edge | fora |
| IdP, MFA, recuperação de conta | autenticação externa | fora |
| Firewall de rede, segmentação | infraestrutura | fora |
| Scanning de dependência, segredo, SBOM | CI / Sigstore | fora |

Regra de ouro: **se o controle depende de inspecionar payload em busca de "ataque", não é do
router.** Se depende de saber a classe semântica da operação, é do router.

## 2. Ativos e adversários

Ativos: sessão do usuário, dados de domínio, ferramentas MCP/WebMCP e seus escopos, tokens de agente,
integridade de asset e de manifesto.

Adversários considerados:

- página cross-origin ou iframe tentando agir com o cookie do usuário;
- subdomínio comprometido tentando plantar cookie (cookie tossing);
- rede intermediária tentando smuggling, cache poisoning ou downgrade;
- conteúdo injetado em ferramenta ou saída de modelo tentando virar instrução;
- dependência ou build comprometido tentando alterar o que é servido;
- cliente lento ou abusivo tentando esgotar conexão, memória ou CPU.

Fora de escopo: atacante com o processo do servidor, `root`, ou com a chave de assinatura do build.
Nenhum header salva esse caso.

## 3. Ordem do pipeline

A ordem é invariante; segurança não entra "depois" da autorização.

| # | Estágio | Pergunta | Quem responde |
|---|---|---|---|
| 1 | Edge | conexão é TLS? veio de 0-RTT? | edge; router lê só o que é confiável |
| 2 | Parse | framing é inequívoco? método/target existem? | `hyper` |
| 3 | Normalize | header tem control char? tamanho passou? | router |
| 4 | Match | qual operação? | registry fechado |
| 5 | Origin gate | `Origin`/`Sec-Fetch-*` permitem esta superfície? | router + manifesto |
| 6 | Auth decision | sessão válida? IP policy satisfeita? | `auth-auy` + política |
| 7 | Authorize | esta origem/ação tem permissão? | `auth-auy::Decision` |
| 8 | Guards | CSRF, content-type, corpo, limites, concorrência | router + `input-auy` |
| 9 | Execute | `Input` válido? | `input-auy` + módulo |
| 10 | Project | que tipo de resposta? que headers? cache? | router + `html-auy` |
| 11 | Telemetry | negação auditada? sem PII? | router |

**CSRF nunca depois do efeito.** A origem é checada antes da autenticação; o token é checado
depois do parse do corpo e antes do caso de uso (estágio 8). Rate limit e IP policy são política
do adaptador, não `Decision`: podem negar cedo, mas não concedem autoridade.

## 4. CSRF

Aplica-se a toda operação que aceita método não seguro **e** autentica por cookie. API com bearer
token não usa CSRF; usa CORS e `Authorization` explícito.

1. **Gate de origem primeiro.** `Origin` presente e fora da allowlist → `403` antes de ler o corpo.
   `Origin` ausente não autoriza: cai para o token. `Sec-Fetch-Site: cross-site` é sinal adicional de
   rejeição, nunca a única prova (header é falsificável fora do browser).
2. **Token de sessão.** `auth-auy` emite `HMAC(secret, session_id || nonce)`, rotacionado no login.
   Vai em cookie `__Host-` e no corpo (`_csrf`) ou header `X-CSRF-Token`; comparação em tempo
   constante. Double-submit assinado, não o ingênuo: cookie e token precisam casar e a assinatura
   amarrar à sessão.
3. **`SameSite` é complemento.** `Lax` por default, `Strict` no sensível. Não substitui token:
   navegador antigo, mesmo site e subdomínio não são garantia.
4. **JSON CSRF.** Endpoint JSON exige `Content-Type: application/json`; `text/plain` e
   `application/x-www-form-urlencoded` são rejeitados. Preflight não protege request simples.
5. **Login e logout CSRF** também têm token.
6. Token nunca em URL. Resposta que depende de cookie leva `Vary: Origin` e, em cache privado,
   `Vary: Cookie`; se autenticada, `private` ou `no-store`.

## 5. XSS

O router não filtra entrada em busca de payload; isso é must-be-wrong e cria falsa segurança. A
prevenção é na projeção:

- `html-auy` escapa por contexto (elemento, atributo, URL, JS). Módulo nunca devolve HTML cru.
- `Content-Type` sempre explícito: `text/html; charset=utf-8` para HTML, `application/json` para
  JSON, tipo real para asset. Upload sai com `Content-Disposition: attachment` e `nosniff`.
- **CSP estrita com nonce por resposta** em HTML:
  `default-src 'none'; script-src 'nonce-…' 'strict-dynamic'; base-uri 'none'; form-action 'self';
  object-src 'none'; frame-ancestors …`. Report-only primeiro, enforce depois; `unsafe-inline` nunca.
- Trusted Types quando o browser suporta; o nonce vem do `html-auy`, o header do router.
- `X-XSS-Protection` e `Expect-CT` são obsoletos e não entram.

## 6. Headers, cookies e CORS

### 6.1 Baseline

| Header | Default | Exceção |
|---|---|---|
| `Strict-Transport-Security` | `max-age=31536000; includeSubDomains` no edge | `preload` exige ADR e compromisso de subdomínios |
| `X-Content-Type-Options` | `nosniff` | nunca |
| `Referrer-Policy` | `strict-origin-when-cross-origin` | `no-referrer` por manifesto |
| `Content-Security-Policy` | nonce estrita em HTML; ausente em JSON/asset | report-only e exceções com ADR |
| `Cross-Origin-Opener-Policy` | `same-origin` | relaxar só para popup de OAuth declarado |
| `Cross-Origin-Resource-Policy` | `same-origin` | `same-site`/`cross-origin` por manifesto |
| `Permissions-Policy` | nega tudo que não é usado | feature por manifesto |
| `X-Frame-Options` | `DENY` | companheiro legado de `frame-ancestors` |
| `Cache-Control` | `no-store` se autenticado; `private`; `s-maxage` só declarado | plano de cache |
| `Access-Control-Allow-Origin` | allowlist + `Vary: Origin` | nunca `*` com credenciais |
| `Server` | omitido | fingerprinting, não segurança |

O conjunto de headers é canônico em `MODULE.md`. Acrescentar um header é mudança de contrato e exige
ADR; o default de middleware não é desculpa.

### 6.2 Cookies

`Secure; HttpOnly; SameSite=Lax; Path=/`, sem `Domain`, prefixo `__Host-` sempre que possível;
`__Http-` (Secure + HttpOnly) só quando o escopo exige path ou domain, e `__Host-Http-` quando os
dois são necessários. Rotação de sessão no login e no logout; invalidação no servidor. `Set-Cookie`
nunca em resposta cacheável.

### 6.3 CORS

Allowlist do manifesto, `Vary: Origin`, sem `*` com credenciais, sem refletir `Origin` arbitrário.
Preflight responde só para origem permitida e método permitido. CORS não é autorização: é política de
leitura do browser.

## 7. IP, cadeia de proxy e rate limit

`remote_ip` é **hint**, não identidade (0-RTT, proxy, NAT). O router só deriva client IP de cadeia
declarada: `trusted_proxies` em CIDR, caminhada da direita para a esquerda com número de hops
limitado; sem proxy confiável, usa o peer. `X-Forwarded-For` de peer não confiável é ignorado.

`IpPolicy` (allow/deny CIDR) é política do manifesto, aplicada especialmente a superfície
administrativa com default deny. Nunca é a única autorização: combina com sessão e decisão. IPv6 é
parseado para `IpAddr` e comparado por bits, não string.

Rate limit: token bucket, memória bounded com evicção, chave = rota + identidade + IP. A decisão de
fail-open ou fail-closed quando o limitador satura é declarada, não implícita.

## 8. Regras de rejeição no boot

É aqui que o router fica mais ativo que o normal: ele recusa subir.

| Regra | Razão |
|---|---|
| rota mutante + cookie auth + sem estratégia CSRF | CSRF impossível de garantir depois |
| superfície administrativa sem `AuthzPolicy` | admin por obscuridade |
| `Access-Control-Allow-Origin: *` com credenciais | qualquer origem lê sessão |
| cookie de sessão sem `Secure`/prefixo em rota browser | roubo por rede ou subdomínio |
| `trust_forwarded_headers` sem `trusted_proxies` | spoofing de IP trivial |
| `Vary` ausente onde a política lê header | cache poisoning |
| compressão em resposta autenticada com segredo + input do atacante | BREACH |
| origem declarada sem TLS/ HSTS no edge | downgrade |
| `Vary: *` ou `immutable` em URL sem hash | cache inútil ou conteúdo errado |
| ferramenta WebMCP exposta sem `exposedTo`/`fromOrigins` e sem `tools` policy | exposição a origin alheia |

## 9. Postura por origem (zero-instance)

No boot, `finish` produz um relatório determinístico por origem: controles ligados, controles
delegados ao edge, exceções ativas e a decisão que as justifica. Sem configuração por instância e sem
estado mutável: todo ambiente lê a mesma postura do mesmo manifesto.

## 10. Revisão de escopo

### 10.1 O que realmente cabe

- parsing seguro, limites, timeouts de request e de corpo;
- orquestração de origem, CSRF, sessão, IP policy e rate limit antes do work;
- projeção de headers, cookies e cache conforme a classe da resposta;
- validação de manifesto no boot e postura por origem;
- auditoria de negação sem PII e integração com NEL/RUM;
- garantia de que a autorização veio de `auth-auy`, nunca de header, IP ou ordem de middleware.

### 10.2 O que não cabe

- WAF, regex de XSS, lista negra de payload, sanitização de HTML de entrada;
- identidade, MFA, recuperação de conta, gestão de segredo;
- firewall de rede, anti-DDoS, reputação de IP, geo-bloqueio;
- bot detection, CAPTCHA, fingerprint de cliente;
- assinatura de dependência, SBOM, scanning de CVE (CI/Sigstore);
- garantias que só o browser aplica (SRI, CSP, CORP): o router emite a política, o browser a impõe;
- esconder `Server`/`X-Powered-By` como se fosse controle de segurança;
- knob de segurança por módulo (`csrf`, `xss`, `ip_allow` em `Module`).

### 10.3 O que torna diferencial

| Capacidade | Roteador comum | Framework com middleware | `router-auy` |
|---|---|---|---|
| Segurança default | não | parcial e global | por classe de rota, derivada do manifesto |
| CSRF | biblioteca opcional | middleware global opcional | parte da decisão de auth, antes do work |
| Boot | aceita qualquer config | aceita qualquer config | recusa manifesto inseguro |
| IP | string do request | middleware | cadeia de proxy declarada; hint, não identidade |
| Headers | manuais | plugin | projeção por tipo de resposta |
| Cache | manual | plugin | `Vary`/`no-store` derivados da política |
| Origem | CORS manual | middleware | allowlist do manifesto, nunca do request |
| Prova | testes do app | testes do app | `fire-test` hostil + prova no browser |

O diferencial não é "mais headers". É **saber o que a rota é** e aplicar só o controle que aquela
classe exige, com a política vindo de um lugar só.

## 11. Prova

| Caso hostil | Expectativa |
|---|---|
| form cross-origin com cookie válido | `403` antes do efeito |
| replay de token após login | `403` |
| login CSRF | `403` |
| XSS refletido em campo de módulo | escaping por contexto; CSP bloqueia inline |
| JSON CSRF com `text/plain` | `415` |
| `X-Forwarded-For` forjado por peer não confiável | ignorado |
| request 0-RTT com IP trocado | IP não vira autoridade |
| cache poisoning por header não listado em `Vary` | `Vary` correto ou `no-store` |
| cookie tossing de subdomínio | `__Host-` rejeita |
| clickjacking | `frame-ancestors`/`DENY` |
| `CL` + `TE` no mesmo request | rejeitado |
| slowloris | timeout do edge |
| ferramenta WebMCP chamada por origin não exposta | recusada |

## 12. Decisões pendentes

- **D-H1**: quais headers entram no conjunto canônico de `MODULE.md` (CSP, COOP, CORP,
  Permissions-Policy) e com que ADR.
- **D-H2**: token CSRF assinado (stateless) ou synchronizer (estado no servidor).
- **D-H3**: modelo de cadeia de proxy confiável e limite de hops.
- **D-H4**: rate limiter fail-open ou fail-closed na saturação.
- **D-H5**: duração e critério de saída do CSP report-only.
- **D-H6**: custo por requisição do pipeline de segurança, medido com `auy measure`.

## 13. Próximo passo

Implementar na ordem em que a falha é mais cara: (1) validação de manifesto no boot, (2) origin gate
e CSRF junto da decisão de auth, (3) headers/cookies/cache por classe, (4) IP e rate limit, (5) casos
hostis do `fire-test` com prova no browser. O conjunto de headers só vira código depois de D-H1.
