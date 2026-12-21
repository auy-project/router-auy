# Exemplo de Implementação Moderna HTTP + URI — Parte 1

[Índice](EXEMPLO-IMPLEMENTACAO.md)

---

## 1. Stack Completo de Headers

### 1.1 Resposta HTML (Documento Principal)

```http
HTTP/1.1 200 OK
Content-Type: text/html; charset=utf-8
Content-Language: pt-BR
Content-Length: 28473
Cache-Control: no-cache
ETag: "7c8a3f9b1e2d4a6c"
Last-Modified: Tue, 21 Jul 2026 14:30:00 GMT
Strict-Transport-Security: max-age=63072000; includeSubDomains; preload
Content-Security-Policy: script-src 'nonce-a1b2c3d4e5f6'; object-src 'none'; base-uri 'none'
X-Content-Type-Options: nosniff
Referrer-Policy: strict-origin-when-cross-origin
Permissions-Policy: geolocation=(), camera=(), microphone=(), payment=(), usb=()
X-Frame-Options: DENY
Cross-Origin-Resource-Policy: same-origin
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
Reporting-Endpoints: nel="https://example.com/nel-reports"
NEL: {"report_to":"nel","max_age":31556952}
```

### 1.2 Resposta JSON (API)

```http
HTTP/1.1 200 OK
Content-Type: application/json; charset=utf-8
Cache-Control: private, max-age=60
ETag: "a1b2c3d4e5f6"
Vary: Accept-Encoding, Origin
Access-Control-Allow-Origin: https://app.example.com
Access-Control-Allow-Credentials: true
Access-Control-Expose-Headers: X-Request-Id
X-Request-Id: 7c8a3f9b-1e2d-4a6c-b3f5-8e7d1c2a4b6f
Strict-Transport-Security: max-age=63072000; includeSubDomains; preload
X-Content-Type-Options: nosniff
```

### 1.3 Resposta de Asset Versionado (JS/CSS/Imagem)

```http
HTTP/1.1 200 OK
Content-Type: text/javascript; charset=utf-8
Cache-Control: public, max-age=31536000, immutable
ETag: "d4e5f6a7b8c9"
Content-Encoding: br
Vary: Accept-Encoding
Strict-Transport-Security: max-age=63072000; includeSubDomains; preload
X-Content-Type-Options: nosniff
Cross-Origin-Resource-Policy: cross-origin
```

---

## 2. Configuração de Servidor (Nginx)

```nginx
# nginx.conf — Configuração moderna HTTP/2 + HTTP/3

server {
    listen 443 ssl http2;
    listen [::]:443 ssl http2;
    listen 443 quic reuseport;
    listen [::]:443 quic reuseport;
    http2 on;
    http3 on;

    server_name example.com;

    # TLS moderno
    ssl_certificate     /etc/ssl/certs/example.com.pem;
    ssl_certificate_key /etc/ssl/private/example.com.key;
    ssl_protocols       TLSv1.2 TLSv1.3;
    ssl_ciphers         ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256;
    ssl_prefer_server_ciphers off;
    ssl_session_cache   shared:SSL:10m;
    ssl_session_timeout 1d;
    ssl_session_tickets off;

    # HSTS
    add_header Strict-Transport-Security "max-age=63072000; includeSubDomains; preload" always;

    # Segurança
    add_header X-Content-Type-Options nosniff always;
    add_header X-Frame-Options DENY always;
    add_header Referrer-Policy "strict-origin-when-cross-origin" always;
    add_header Permissions-Policy "geolocation=(), camera=(), microphone=()" always;

    # Compressão Brotli + Gzip
    brotli on;
    brotli_types text/plain text/css application/json application/javascript text/xml
                 application/xml text/javascript image/svg+xml application/manifest+json;
    brotli_comp_level 6;
    gzip on;
    gzip_types text/plain text/css application/json application/javascript text/xml
               application/xml text/javascript image/svg+xml;
    gzip_min_length 256;
    gzip_comp_level 6;
    gzip_vary on;

    # Assets versionados (cache imutável)
    location /assets/ {
        expires 1y;
        add_header Cache-Control "public, max-age=31536000, immutable";
        add_header Cross-Origin-Resource-Policy cross-origin;
        try_files $uri =404;
    }

    # HTML principal (sempre validar)
    location / {
        expires -1;
        add_header Cache-Control "no-cache";
        add_header Cross-Origin-Resource-Policy same-origin;

        # CSP com nonce (gerado dinamicamente)
        set $csp_nonce "a1b2c3d4e5f6";
        add_header Content-Security-Policy "script-src 'nonce-$csp_nonce'; object-src 'none'; base-uri 'none'" always;

        try_files $uri $uri/ /index.html;
    }

    # API
    location /api/ {
        expires -1;
        add_header Cache-Control "no-store";
        add_header Access-Control-Allow-Origin "https://app.example.com" always;
        add_header Access-Control-Allow-Credentials "true" always;
        add_header Access-Control-Allow-Methods "GET, POST, PUT, PATCH, DELETE, OPTIONS" always;
        add_header Access-Control-Allow-Headers "Content-Type, Authorization, If-Match" always;
        add_header Vary "Origin" always;

        if ($request_method = OPTIONS) {
            add_header Content-Length 0;
            add_header Content-Type text/plain;
            return 204;
        }

        proxy_pass http://backend:3000;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # Redirecionamento HTTP → HTTPS
    error_page 497 =301 https://$host$request_uri;
}

# HTTP → HTTPS redirect
server {
    listen 80;
    listen [::]:80;
    server_name example.com www.example.com;
    return 301 https://example.com$request_uri;
}

# www → non-www
server {
    listen 443 ssl http2;
    server_name www.example.com;
    return 301 https://example.com$request_uri;
}
```

---

## 3. Aplicação Web (Node.js + Express)

```js
import express from 'express';
import crypto from 'node:crypto';
import { rateLimit } from 'express-rate-limit';

const app = express();

app.disable('x-powered-by');

// Geração de nonce CSP por request
app.use((req, res, next) => {
  const nonce = crypto.randomBytes(16).toString('base64url');
  res.locals.cspNonce = nonce;

  res.setHeader(
    'Content-Security-Policy',
    `script-src 'nonce-${nonce}'; object-src 'none'; base-uri 'none'`
  );
  next();
});

// Headers de segurança globais
app.use((req, res, next) => {
  res.setHeader('Strict-Transport-Security', 'max-age=63072000; includeSubDomains; preload');
  res.setHeader('X-Content-Type-Options', 'nosniff');
  res.setHeader('X-Frame-Options', 'DENY');
  res.setHeader('Referrer-Policy', 'strict-origin-when-cross-origin');
  res.setHeader('Permissions-Policy', 'geolocation=(), camera=(), microphone=()');
  res.setHeader('Cross-Origin-Resource-Policy', 'same-origin');
  res.setHeader('Cross-Origin-Opener-Policy', 'same-origin');
  next();
});

// Client Hints opt-in
app.use((req, res, next) => {
  res.setHeader(
    'Accept-CH',
    'Sec-CH-UA-Model, Sec-CH-UA-Form-Factors, Sec-CH-Prefers-Color-Scheme, Downlink'
  );
  next();
});

// Rate limiting
const limiter = rateLimit({
  windowMs: 60 * 1000,
  max: 100,
  standardHeaders: true,
  legacyHeaders: false,
  handler: (req, res) => {
    res.status(429).json({
      error: 'too_many_requests',
      message: 'Rate limit exceeded',
      retryAfter: res.getHeader('Retry-After')
    });
  }
});

app.use('/api/', limiter);

// Parse condicional com ETag
app.use(express.json());
app.use(express.urlencoded({ extended: true }));

// Rota com ETag e validação condicional
app.get('/api/users/:id', (req, res) => {
  const user = { id: req.params.id, name: 'Alice', email: 'alice@example.com' };
  const etag = crypto.createHash('sha256').update(JSON.stringify(user)).digest('hex');

  res.setHeader('ETag', `"${etag}"`);
  res.setHeader('Cache-Control', 'private, max-age=60');
  res.setHeader('Vary', 'Accept-Encoding, Origin');

  // 304 Not Modified
  if (req.headers['if-none-match'] === `"${etag}"`) {
    return res.status(304).end();
  }

  res.json(user);
});

// PUT com optimistic locking
app.put('/api/users/:id', (req, res) => {
  const etag = req.headers['if-match'];

  if (!etag) {
    return res.status(428).json({
      error: 'precondition_required',
      message: 'Send If-Match header with current ETag'
    });
  }

  // Simula conflito
  const currentEtag = '"current-etag-value"';
  if (etag !== currentEtag) {
    return res.status(412).json({
      error: 'precondition_failed',
      message: 'Resource modified by another client'
    });
  }

  const newEtag = crypto.randomBytes(16).toString('hex');
  res.setHeader('ETag', `"${newEtag}"`);
  res.status(200).json({ updated: true, etag: newEtag });
});

// POST com 201 Created + Location
app.post('/api/users', (req, res) => {
  const newUser = { id: crypto.randomUUID(), ...req.body };
  res.setHeader('Location', `/api/users/${newUser.id}`);
  res.status(201).json(newUser);
});

// DELETE com 204 No Content
app.delete('/api/users/:id', (req, res) => {
  res.status(204).end();
});

// Tratamento de erros
app.use((err, req, res, next) => {
  const requestId = crypto.randomUUID();
  res.setHeader('X-Request-Id', requestId);

  const status = err.status || 500;
  res.status(status).json({
    error: status === 500 ? 'internal_error' : 'request_error',
    message: status === 500 ? 'An unexpected error occurred' : err.message,
    requestId
  });

  console.error(`[${requestId}] ${err.stack || err}`);
});

app.listen(3000);
```

---

## 4. API REST Segura

### 4.1 Estrutura de Endpoints

| Método | Path                      | Body | Cache           | Auth     | Idempotente |
|--------|---------------------------|------|-----------------|----------|-------------|
| GET    | `/api/v1/users`           | ❌   | `max-age=60`    | Bearer   | ✅          |
| GET    | `/api/v1/users/{id}`      | ❌   | `max-age=60`    | Bearer   | ✅          |
| POST   | `/api/v1/users`           | ✅   | `no-store`      | Bearer   | ❌          |
| PUT    | `/api/v1/users/{id}`      | ✅   | `no-store`      | Bearer+ETag | ✅       |
| PATCH  | `/api/v1/users/{id}`      | ✅   | `no-store`      | Bearer+ETag | ❌       |
| DELETE | `/api/v1/users/{id}`      | ❌   | `no-store`      | Bearer   | ✅          |

### 4.2 CORS Configurado por Origem

```js
const ALLOWED_ORIGINS = [
  'https://app.example.com',
  'https://admin.example.com'
];

app.use('/api/', (req, res, next) => {
  const origin = req.headers.origin;
  if (ALLOWED_ORIGINS.includes(origin)) {
    res.setHeader('Access-Control-Allow-Origin', origin);
    res.setHeader('Access-Control-Allow-Credentials', 'true');
    res.setHeader('Vary', 'Origin');
  }

  if (req.method === 'OPTIONS') {
    res.setHeader('Access-Control-Allow-Methods', 'GET, POST, PUT, PATCH, DELETE');
    res.setHeader('Access-Control-Allow-Headers', 'Content-Type, Authorization, If-Match, If-None-Match');
    res.setHeader('Access-Control-Max-Age', '86400');
    return res.status(204).end();
  }

  next();
});
```

### 4.3 Paginação e Filtros via Query

```
GET /api/v1/users?role=admin&status=active&page=2&limit=20&sort=created_at:desc

Response:
{
  "data": [...],
  "pagination": {
    "page": 2,
    "limit": 20,
    "total": 156,
    "totalPages": 8,
    "next": "/api/v1/users?role=admin&page=3&limit=20",
    "prev": "/api/v1/users?role=admin&page=1&limit=20"
  }
}
```

---

## 5. Frontend HTML + JS Moderno

```html
<!DOCTYPE html>
<html lang="pt-BR">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Aplicação Moderna</title>

  <!-- DNS Prefetch + Preconnect -->
  <link rel="dns-prefetch" href="https://api.example.com">
  <link rel="preconnect" href="https://api.example.com" crossorigin>

  <!-- CSS versionado (cache imutável) -->
  <link rel="stylesheet" href="/assets/styles.a1b2c3d4.css" nonce="a1b2c3d4e5f6">
</head>
<body>
  <div id="app"></div>

  <!-- JS versionado com nonce CSP -->
  <script src="/assets/app.a1b2c3d4.js" type="module" nonce="a1b2c3d4e5f6"></script>
</body>
</html>
```

```js
// app.js — Frontend moderno

// Feature detection em vez de browser detection
const supportsWebP = () => {
  const canvas = document.createElement('canvas');
  return canvas.toDataURL('image/webp').startsWith('data:image/webp');
};

// Client Hints via JS (onde disponível)
const getClientHints = async () => {
  if (navigator.userAgentData) {
    const hints = await navigator.userAgentData.getHighEntropyValues([
      'platform', 'platformVersion', 'model', 'uaFullVersion'
    ]);
    return hints;
  }
  return null;
};

// Fetch com credentials e conditional request
const apiFetch = async (url, options = {}) => {
  const token = sessionStorage.getItem('access_token');

  const headers = {
    'Content-Type': 'application/json',
    ...(token && { Authorization: `Bearer ${token}` }),
    ...options.headers
  };

  const response = await fetch(url, {
    ...options,
    headers,
    credentials: 'include'
  });

  if (response.status === 401) {
    // Refresh token flow
    const refreshed = await refreshToken();
    if (refreshed) return apiFetch(url, options);
    window.location.href = '/login';
  }

  return response;
};

// Text fragments para links internos
const link = document.createElement('a');
link.href = 'https://example.com/page#:~:text=palavra-chave';
link.rel = 'noopener';
link.textContent = 'Ver detalhes';
document.body.appendChild(link);

// Media fragments para vídeo
const video = document.createElement('video');
video.controls = true;
video.src = '/video.mp4#t=30,60'; // Trecho 30s-60s
document.body.appendChild(video);

// Blob URL com gerenciamento de memória
const loadImage = async (url) => {
  const response = await fetch(url);
  const blob = await response.blob();
  const blobUrl = URL.createObjectURL(blob);

  const img = new Image();
  img.src = blobUrl;
  img.onload = () => URL.revokeObjectURL(blobUrl);
  document.body.appendChild(img);
};
```

---

