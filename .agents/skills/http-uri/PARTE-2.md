# Exemplo de Implementação Moderna HTTP + URI — Parte 2

[Índice](EXEMPLO-IMPLEMENTACAO.md)

---

## 6. Autenticação com Bearer + Refresh Token

```http
### Login Request
POST /api/auth/login HTTP/1.1
Content-Type: application/json

{
  "email": "user@example.com",
  "password": "secure-password"
}

### Login Response (201 Created)
HTTP/1.1 201 Created
Content-Type: application/json
Cache-Control: no-store
Set-Cookie: __Host-refresh_token=eyJhbGci...; Secure; HttpOnly; SameSite=Strict; Path=/api/auth; Max-Age=2592000

{
  "access_token": "eyJhbGciOiJIUzI1NiIs...",
  "expires_in": 900,
  "token_type": "Bearer"
}

### API Request com Bearer
GET /api/v1/users HTTP/1.1
Authorization: Bearer eyJhbGciOiJIUzI1NiIs...

### Refresh Token Request
POST /api/auth/refresh HTTP/1.1
Cookie: __Host-refresh_token=eyJhbGci...

### Refresh Response
HTTP/1.1 200 OK
Set-Cookie: __Host-refresh_token=eyJnew...; Secure; HttpOnly; SameSite=Strict; Path=/api/auth; Max-Age=2592000

{
  "access_token": "eyJnew...",
  "expires_in": 900
}
```

```js
// Servidor — Refresh Token
app.post('/api/auth/login', async (req, res) => {
  const { email, password } = req.body;

  // Valida credenciais...
  const accessToken = generateAccessToken({ sub: userId });
  const refreshToken = generateRefreshToken({ sub: userId });

  res.setHeader('Cache-Control', 'no-store');
  res.cookie('__Host-refresh_token', refreshToken, {
    secure: true,
    httpOnly: true,
    sameSite: 'strict',
    path: '/api/auth',
    maxAge: 30 * 24 * 60 * 60 * 1000 // 30 days
  });

  res.status(201).json({
    access_token: accessToken,
    expires_in: 900,
    token_type: 'Bearer'
  });
});

app.post('/api/auth/refresh', (req, res) => {
  const refreshToken = req.cookies?.__Host-refresh_token;
  if (!refreshToken) return res.sendStatus(401);

  try {
    const payload = verifyRefreshToken(refreshToken);
    const newAccess = generateAccessToken({ sub: payload.sub });
    const newRefresh = generateRefreshToken({ sub: payload.sub });

    // Rotate refresh token
    res.cookie('__Host-refresh_token', newRefresh, {
      secure: true,
      httpOnly: true,
      sameSite: 'strict',
      path: '/api/auth',
      maxAge: 30 * 24 * 60 * 60 * 1000
    });

    res.json({ access_token: newAccess, expires_in: 900 });
  } catch {
    res.status(401).json({ error: 'invalid_token' });
  }
});
```

---

## 7. Cookies Seguros

```http
# Cookie de sessão (máxima segurança)
Set-Cookie: __Host-session=abc123; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=86400

# Cookie de preferência (Lax, permitido em navegação GET)
Set-Cookie: lang=pt-BR; Secure; SameSite=Lax; Path=/; Max-Age=31536000

# Cookie third-party (analytics) — evitar quando possível
Set-Cookie: _ga=GA1.2.123456789; Secure; SameSite=None; Path=/; Max-Age=63072000

# Remoção de cookie
Set-Cookie: __Host-session=; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=0

# Remoção em massa
Clear-Site-Data: "cookies"
```

---

## 8. Cache Estratégico

| Tipo de Recurso         | Cache-Control                          | Validação         | Cache Busting       |
|-------------------------|----------------------------------------|-------------------|---------------------|
| HTML (app shell)        | `no-cache`                             | ETag + Last-Mod   | ❌                  |
| JS/CSS versionado       | `public, max-age=31536000, immutable`  | ETag              | Hash no filename    |
| Imagens não versionadas | `public, max-age=86400`                | ETag              | ?v=hash opcional    |
| Favicon                 | `public, max-age=604800`               | ETag              | ❌                  |
| Web Font (WOFF2)        | `public, max-age=31536000, immutable`  | ETag              | Hash no filename    |
| API (dados mutáveis)    | `no-store`                             | —                 | ❌                  |
| API (dados semi-estáticos) | `public, max-age=60`               | ETag              | ❌                  |
| Dados sensíveis         | `no-store, private`                    | —                 | ❌                  |
| Conteúdo personalizado  | `no-cache, private`                    | ETag + Last-Mod   | ❌                  |

### HTML com Cache Busting via Assets

```html
<link rel="stylesheet" href="/assets/app.a1b2c3d4.css">
<script src="/assets/vendor.e5f6g7h8.js" type="module"></script>
<script src="/assets/main.i9j0k1l2.js" type="module"></script>
```

---

## 9. Client Hints para Adaptação

```http
# Servidor solicita hints específicos
Accept-CH: Sec-CH-UA-Model, Sec-CH-UA-Form-Factors, Sec-CH-Prefers-Color-Scheme, Downlink

# Browser envia low entropy (sempre):
Sec-CH-UA: "Chrome";v="143", "Chromium";v="143"
Sec-CH-UA-Platform: "Android"
Sec-CH-UA-Mobile: ?1

# Browser envia high entropy (após opt-in):
Sec-CH-UA-Model: "Pixel 9"
Sec-CH-UA-Form-Factors: "Mobile"
Sec-CH-Prefers-Color-Scheme: "dark"
Downlink: "5.0"

# Cache varia conforme hints
Vary: Sec-CH-UA-Model, Sec-CH-UA-Form-Factors, Sec-CH-Prefers-Color-Scheme
```

### Uso no Servidor (Node.js)

```js
app.get('/api/adaptive-content', (req, res) => {
  const prefersDark = req.headers['sec-ch-prefers-color-scheme'] === 'dark';
  const isMobile = req.headers['sec-ch-ua-mobile'] === '?1';
  const downlink = parseFloat(req.headers['downlink'] || '4');

  const quality = downlink >= 4 ? 'high' : downlink >= 1 ? 'medium' : 'low';

  res.setHeader('Vary', 'Sec-CH-Prefers-Color-Scheme, Sec-CH-UA-Mobile, Downlink');
  res.json({
    theme: prefersDark ? 'dark' : 'light',
    layout: isMobile ? 'mobile' : 'desktop',
    quality
  });
});
```

### Uso no Frontend

```js
const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
const connection = navigator.connection?.effectiveType || '4g';

if (prefersDark) document.documentElement.classList.add('dark-theme');
if (prefersReducedMotion) document.documentElement.classList.add('reduce-motion');
if (connection === 'slow-2g' || connection === '2g') {
  // Modo de dados reduzidos
}
```

---

## 10. Compressão e Otimização

### 10.1 Server-Side (Nginx)

```nginx
# Prioridade: Brotli > Gzip
brotli on;
brotli_comp_level 6;
brotli_types text/plain text/css application/json application/javascript
             image/svg+xml application/manifest+json font/woff2;

gzip on;
gzip_comp_level 6;
gzip_min_length 256;
gzip_types text/plain text/css application/json application/javascript
           image/svg+xml;
gzip_vary on;
```

### 10.2 Compression Dictionary Transport (RFC 9842)

```http
# Request (cliente oferece dicionário)
Available-Dictionary: <sha256-of-dictionary>

# Response (servidor usa dicionário)
Use-As-Dictionary: match="/app/*"
Content-Encoding: dcb
Dictionary-ID: <identifier>
```

### 10.3 Server Timing

```http
Server-Timing: db;dur=23, cache;desc="hit", api;dur=150
```

---

## 11. Tratamento de Erros e Rate Limiting

```http
### 400 Bad Request
HTTP/1.1 400 Bad Request
Content-Type: application/json
Cache-Control: no-store

{
  "error": "validation_error",
  "message": "Invalid email format",
  "details": [
    { "field": "email", "code": "invalid_format", "value": "not-an-email" }
  ]
}

### 401 Unauthorized
HTTP/1.1 401 Unauthorized
WWW-Authenticate: Bearer realm="api", error="invalid_token", error_description="Token expired"

### 403 Forbidden
HTTP/1.1 403 Forbidden
Content-Type: application/json
Cache-Control: no-store

{
  "error": "insufficient_permissions",
  "message": "Admin role required"
}

### 404 Not Found
HTTP/1.1 404 Not Found
Cache-Control: no-store

{
  "error": "not_found",
  "message": "User with id '999' not found"
}

### 409 Conflict
HTTP/1.1 409 Conflict
Content-Type: application/json
Cache-Control: no-store

{
  "error": "conflict",
  "message": "Username already taken"
}

### 412 Precondition Failed
HTTP/1.1 412 Precondition Failed
Content-Type: application/json
Cache-Control: no-store

{
  "error": "precondition_failed",
  "message": "Resource modified by another user"
}

### 429 Too Many Requests
HTTP/1.1 429 Too Many Requests
Retry-After: 120
Content-Type: application/json
Cache-Control: no-store

{
  "error": "too_many_requests",
  "message": "Rate limit exceeded. Retry after 120 seconds"
}

### 500 Internal Server Error
HTTP/1.1 500 Internal Server Error
Content-Type: application/json
Cache-Control: no-store

{
  "error": "internal_error",
  "message": "Unexpected server error",
  "requestId": "7c8a3f9b-1e2d-4a6c-b3f5-8e7d1c2a4b6f"
}
```

---

## 12. Segurança em Camadas

```
┌─────────────────────────────────────────────────────────────┐
│                     TRANSPORT LAYER                         │
│  TLS 1.2/1.3  │  HSTS  │  HTTPS enforced                   │
├─────────────────────────────────────────────────────────────┤
│                     HTTP LAYER                              │
│  CSP  │  X-Content-Type-Options  │  X-Frame-Options         │
│  Referrer-Policy  │  Permissions-Policy                    │
├─────────────────────────────────────────────────────────────┤
│                     CROSS-ORIGIN LAYER                      │
│  CORS  │  CORP  │  COOP  │  COEP  │  Fetch Metadata        │
├─────────────────────────────────────────────────────────────┤
│                     SESSION LAYER                           │
│  Secure │ HttpOnly │ SameSite │ __Host- prefix              │
│  Bearer tokens │ Refresh rotation │ Short-lived access      │
├─────────────────────────────────────────────────────────────┤
│                     APPLICATION LAYER                       │
│  Input validation │ Rate limiting │ CSRF protection         │
│  Output encoding │ Parameterized queries                    │
└─────────────────────────────────────────────────────────────┘
```

### 12.1 Fetch Metadata — Resource Isolation Policy

```js
// Servidor valida Fetch Metadata para bloquear abusos
app.use((req, res, next) => {
  const site = req.headers['sec-fetch-site'];
  const mode = req.headers['sec-fetch-mode'];
  const dest = req.headers['sec-fetch-dest'];

  // API só deve ser acessada via fetch/XHR, não via navegação direta
  if (req.path.startsWith('/api/')) {
    if (dest === 'document') {
      return res.status(403).json({ error: 'API cannot be navigated directly' });
    }
  }

  // Endpoints admin só de mesma origem
  if (req.path.startsWith('/admin/')) {
    if (site !== 'same-origin') {
      return res.status(403).json({ error: 'Admin requires same-origin' });
    }
  }

  next();
});
```

### 12.2 Strict CSP com Nonce

```http
Content-Security-Policy:
  script-src 'nonce-{RANDOM}';
  object-src 'none';
  base-uri 'none';
  form-action 'self';
  frame-ancestors 'none';
  upgrade-insecure-requests;
```

```html
<script nonce="a1b2c3d4e5f6" src="/assets/app.a1b2c3d4.js"></script>
```

---

## 13. URI Schemes e Construção de URLs

### 13.1 API REST — Estrutura de Path URI

```javascript
// Construção correta de URLs com URL API
const apiUrl = new URL('https://api.example.com/v1');

apiUrl.pathname = `/users/${userId}/orders`;
apiUrl.searchParams.set('page', '2');
apiUrl.searchParams.set('limit', '20');
apiUrl.searchParams.set('sort', 'created_at:desc');

fetch(apiUrl.toString());
// → https://api.example.com/v1/users/42/orders?page=2&limit=20&sort=created_at%3Adesc
```

### 13.2 Uso Correto de Fragment vs Query

```javascript
// Query: dados para o servidor
new URL('https://example.com/search?q=javascript&lang=pt-BR');

// Fragment: dados do cliente / navegação na página
new URL('https://example.com/docs#section-3');

// Text fragment: destaque de texto
new URL('https://example.com/page#:~:text=HTTP%20semantics');

// Media fragment: trecho de vídeo
new URL('https://example.com/video.mp4#t=30,120');

// Múltiplos text fragments
new URL('https://example.com/page#:~:text=HTTP&text=URI');
```

### 13.3 Uso de `blob:` com Gerenciamento de Memória

```javascript
async function loadAvatar(url) {
  const response = await fetch(url);
  const blob = await response.blob();
  const blobUrl = URL.createObjectURL(blob);

  const img = document.getElementById('avatar');
  img.src = blobUrl;
  img.onload = () => URL.revokeObjectURL(blobUrl);
}

// Para MediaStream, usar srcObject em vez de createObjectURL
const video = document.getElementById('camera');
video.srcObject = await navigator.mediaDevices.getUserMedia({ video: true });
```

### 13.4 Uso Correto de `data:` URLs (com moderação)

```html
<!-- ✅ Aceitável: ícone inline pequeno -->
<img src="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24'%3E%3Ccircle cx='12' cy='12' r='10' fill='blue'/%3E%3C/svg%3E"
     alt="Ícone azul">

<!-- ❌ Evitar: dados grandes em data URLs -->
<!-- ❌ Bloqueado: navegação top-level para data: -->
```

### 13.5 Canonicidade de Domínio (www vs non-www)

```nginx
# Escolha: non-www como canônico
server {
    listen 443 ssl http2;
    server_name www.example.com;
    return 301 https://example.com$request_uri;
}

# Ou www como canônico
server {
    listen 443 ssl http2;
    server_name example.com;
    return 301 https://www.example.com$request_uri;
}
```

---

