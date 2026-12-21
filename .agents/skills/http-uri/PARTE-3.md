# Exemplo de Implementação Moderna HTTP + URI — Parte 3

[Índice](EXEMPLO-IMPLEMENTACAO.md)

---

## 14. Progressive Enhancement e Feature Detection

```javascript
// ❌ EVITAR: browser detection
const isChrome = navigator.userAgent.includes('Chrome');

// ✅ PREFERIR: feature detection
const supportsGrid = CSS.supports('display', 'grid');
const supportsWebP = () => {
  const canvas = document.createElement('canvas');
  return canvas.toDataURL('image/webp').startsWith('data:image/webp');
};
const supportsTouch = 'ontouchstart' in window;
const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;

// ✅ Client Hints API (moderno)
const getPlatform = async () => {
  if (navigator.userAgentData) {
    const { platform } = await navigator.userAgentData.getHighEntropyValues(['platform']);
    return platform;
  }
  return 'unknown';
};

// ✅ Detecção de engine (apenas quando necessário)
const engine = (() => {
  const ua = navigator.userAgent;
  if (ua.includes('Firefox')) return 'gecko';
  if (ua.includes('Edg/')) return 'blink';
  if (ua.includes('Chrome')) return 'blink';
  if (ua.includes('Safari')) return 'webkit';
  return 'unknown';
})();

// Progressive Enhancement
if ('geolocation' in navigator) {
  navigator.geolocation.getCurrentPosition(showMap);
} else {
  showStaticMap();
}

if ('share' in navigator) {
  document.getElementById('share-btn').style.display = 'block';
}
```

---

## 15. Monitoramento (NEL)

```http
# Configuração do servidor
Reporting-Endpoints: nel="https://example.com/nel-reports"
NEL: {"report_to":"nel","max_age":31556952,"include_subdomains":true,"failure_fraction":1.0}
```

```json
// Relatório de erro DNS enviado pelo browser
{
  "age": 20,
  "type": "network-error",
  "url": "https://example.com/previous-page",
  "body": {
    "elapsed_time": 18,
    "method": "POST",
    "phase": "dns",
    "protocol": "http/1.1",
    "referrer": "https://example.com/previous-page",
    "sampling_fraction": 1,
    "server_ip": "",
    "status_code": 0,
    "type": "dns.name_not_resolved",
    "url": "https://cdn.example.com/resource.js"
  }
}
```

---

## 16. Checklist de Verificação

### Headers Obrigatórios (toda resposta)

- [ ] `Content-Type` correto para o recurso
- [ ] `Content-Length` (ou Transfer-Encoding: chunked)
- [ ] `X-Content-Type-Options: nosniff`
- [ ] `Strict-Transport-Security` (em produção)

### Headers de Segurança Recomendados

- [ ] `Content-Security-Policy` (strict CSP com nonces)
- [ ] `Referrer-Policy: strict-origin-when-cross-origin`
- [ ] `Permissions-Policy` (restritivo)
- [ ] `X-Frame-Options: DENY` (ou CSP frame-ancestors)

### Cache

- [ ] `Cache-Control` definido conforme tipo de recurso
- [ ] Assets versionados com `immutable` + hash no filename
- [ ] `ETag` para recursos cacheados
- [ ] `Vary` configurado corretamente

### CORS (quando aplicável)

- [ ] `Access-Control-Allow-Origin` específico (nunca `*` com credentials)
- [ ] `Access-Control-Allow-Credentials: true` (se necessário)
- [ ] `Vary: Origin` presente
- [ ] Preflight (OPTIONS) configurado

### URI e Links

- [ ] Apenas `https://` para sub-recursos
- [ ] Sem credenciais em URLs (`user:password@host`)
- [ ] Sem `javascript:` URLs
- [ ] `data:` URLs usadas com moderação
- [ ] `blob:` URLs liberadas após uso
- [ ] Text fragments com `rel="noopener"` cross-origin
- [ ] Domínio canônico definido (www vs non-www)

### Cookies

- [ ] `Secure` + `HttpOnly` para cookies de sessão
- [ ] `SameSite=Strict` (sessão) ou `Lax` (preferências)
- [ ] `__Host-` prefix para session fixation protection
- [ ] Refresh token rotacionado

### Autenticação

- [ ] HTTPS obrigatório
- [ ] Bearer tokens curtos (15 min)
- [ ] Refresh tokens com rotação
- [ ] Basic auth evitado

### Métodos HTTP

- [ ] GET/HEAD são seguros e idempotentes
- [ ] PUT/DELETE são idempotentes
- [ ] POST/PATCH não-idempotentes tratados corretamente
- [ ] OPTIONS para CORS preflight

### Status Codes

- [ ] 201 para criação com `Location` header
- [ ] 204 para deleção sem body
- [ ] 304 para cache válido
- [ ] 308 para redirect permanente (preserva método)
- [ ] 307 para redirect temporário (preserva método)
- [ ] 400/422 para erros de validação
- [ ] 401/403 para erros de autenticação/autorização
- [ ] 404 para recurso não encontrado
- [ ] 409 para conflitos
- [ ] 412 para precondition failed (optimistic locking)
- [ ] 429 para rate limiting com `Retry-After`
- [ ] 500 com `X-Request-Id` para rastreabilidade

### Compressão

- [ ] Brotli habilitado e prioritário
- [ ] Gzip como fallback
- [ ] `Vary: Accept-Encoding`

### Conexão

- [ ] HTTP/2 habilitado
- [ ] HTTP/3 (QUIC) habilitado se possível
- [ ] TLS 1.2 mínimo, TLS 1.3 preferido

### Privacidade

- [ ] Client Hints em vez de User-Agent string
- [ ] Feature detection em vez de browser detection
- [ ] Permissions Policy restritiva
- [ ] Referrer-Policy configurada

### Monitoramento

- [ ] NEL configurado (Network Error Logging)
- [ ] Server-Timing para performance
- [ ] `X-Request-Id` em erros 500
