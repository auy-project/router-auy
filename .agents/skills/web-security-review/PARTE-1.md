# Modern Web Security Implementation — Full Reference Example — Parte 1

[Índice](modern-implementation-example.md)

---

## 1. Infrastructure Layer

### 1.1 TLS — Nginx

```nginx
# /etc/nginx/sites-available/secure-app.example

server {
    listen 80;
    server_name secure-app.example;
    return 301 https://$host$request_uri;
}

server {
    listen 443 ssl http2;
    server_name secure-app.example;

    # Mozilla Intermediate profile (Dec 2024)
    ssl_certificate     /etc/letsencrypt/live/secure-app.example/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/secure-app.example/privkey.pem;
    ssl_protocols       TLSv1.2 TLSv1.3;
    ssl_ciphers         ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384:ECDHE-ECDSA-CHACHA20-POLY1305:ECDHE-RSA-CHACHA20-POLY1305:DHE-RSA-AES128-GCM-SHA256:DHE-RSA-AES256-GCM-SHA384;
    ssl_prefer_server_ciphers off;
    ssl_session_timeout 1d;
    ssl_session_cache   shared:SSL:10m;
    ssl_session_tickets off;

    # HSTS — 2 years, preload
    add_header Strict-Transport-Security "max-age=63072000; includeSubDomains; preload" always;

    # Security headers (see section 3)
    add_header X-Content-Type-Options "nosniff" always;
    add_header Referrer-Policy "strict-origin-when-cross-origin" always;
    add_header Permissions-Policy "geolocation=(), camera=(), microphone=(), payment=(), usb=()" always;
    add_header Cross-Origin-Resource-Policy "same-origin" always;
    add_header Cross-Origin-Opener-Policy "same-origin" always;

    # CSP — Strict nonce-based (see section 3.2)
    set $csp_nonce "";
    if ($request_uri ~* "\.(js|css|png|jpg|svg|woff2)$") { set $csp_nonce ""; }
    add_header Content-Security-Policy "default-src 'none'; script-src 'nonce-$csp_nonce' 'strict-dynamic' 'unsafe-inline' https:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; upgrade-insecure-requests;" always;

    location / {
        proxy_pass http://127.0.0.1:3000;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    }

    location /static/ {
        alias /var/www/secure-app/static/;
        expires 1y;
        add_header Cache-Control "public, immutable";
    }
}
```

### 1.2 Certificate Renewal (Let's Encrypt)

```bash
# /etc/cron.d/certbot-renew
0 3 * * * /usr/bin/certbot renew --quiet --post-hook "systemctl reload nginx"
```

---

## 2. Authentication Layer

### 2.1 Passkeys (WebAuthn) — Registration

```js
// server/routes/auth.js
const crypto = require('crypto');

// Generate registration challenge
app.post('/api/auth/passkey/register/begin', async (req, res) => {
  const user = await db.findUser(req.session.userId);
  const challenge = crypto.randomBytes(32);
  const credentialId = crypto.randomBytes(16);

  // Store challenge temporarily (expires in 5 min)
  await db.storeChallenge({
    userId: user.id,
    challenge: challenge.toString('base64url'),
    type: 'registration',
    expiresAt: Date.now() + 300000,
  });

  const publicKey = {
    challenge: new Uint8Array(challenge),
    rp: { name: 'Secure App', id: 'secure-app.example' },
    user: {
      id: new Uint8Array(Buffer.from(user.id.toString())),
      name: user.email,
      displayName: user.name,
    },
    pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
    authenticatorSelection: {
      residentKey: 'required',
      requireResidentKey: true,
      userVerification: 'preferred',
    },
    attestation: 'none',
    excludeCredentials: [],
  };

  res.json({ publicKey });
});

// Complete registration
app.post('/api/auth/passkey/register/complete', async (req, res) => {
  const { id, rawId, response, type } = req.body;
  const stored = await db.consumeChallenge(req.session.userId, 'registration');

  if (!stored) return res.status(400).json({ error: 'Challenge expired' });

  // Verify attestation (simplified — use @simplewebauthn/server in production)
  const credential = {
    id,
    publicKey: Buffer.from(response.publicKey, 'base64'),
    algorithm: -7,
    transports: response.transports || [],
  };

  await db.storeCredential(req.session.userId, credential);
  res.json({ success: true });
});
```

### 2.2 Passkeys — Authentication

```js
// server/routes/auth.js
app.post('/api/auth/passkey/login/begin', async (req, res) => {
  const challenge = crypto.randomBytes(32);

  await db.storeChallenge({
    userId: null, // anonymous until verified
    challenge: challenge.toString('base64url'),
    type: 'authentication',
    expiresAt: Date.now() + 300000,
  });

  res.json({
    publicKey: {
      challenge: new Uint8Array(challenge),
      rpId: 'secure-app.example',
      allowCredentials: [], // discoverable credentials
      userVerification: 'preferred',
    },
  });
});

app.post('/api/auth/passkey/login/complete', async (req, res) => {
  const { id, response } = req.body;
  const stored = await db.consumeChallenge(null, 'authentication');
  if (!stored) return res.status(400).json({ error: 'Challenge expired' });

  // Verify assertion signature (use @simplewebauthn/server)
  const credential = await db.findCredentialById(id);
  if (!credential) return res.status(400).json({ error: 'Unknown credential' });

  const user = await db.findUser(credential.userId);
  req.session.userId = user.id;
  req.session.regen((err) => {
    if (err) return res.status(500).json({ error: 'Session error' });
    res.json({ success: true, user: { name: user.name, email: user.email } });
  });
});
```

### 2.3 Conditional Mediation (Autofill)

```html
<!-- frontend/login.html -->
<input type="text" name="username" autocomplete="username webauthn" />
```

```js
// frontend/auth.js
async function autoFillPasskey() {
  if (!window.PublicKeyCredential || !navigator.credentials) return;
  try {
    const cred = await navigator.credentials.get({
      publicKey: {
        challenge: new Uint8Array(32),
        rpId: 'secure-app.example',
        allowCredentials: [],
        userVerification: 'preferred',
      },
      mediation: 'conditional',
    });
    if (cred) submitAssertion(cred);
  } catch (err) {
    // User cancelled or no passkey available — fall through to password login
  }
}
```

### 2.4 Session Management

```js
// server/session.js
const session = require('express-session');
const pgSession = require('connect-pg-simple')(session);

app.use(session({
  store: new pgSession({
    pool: db.pool,
    tableName: 'user_sessions',
    createTableIfMissing: true,
  }),
  name: '__Host-SESSIONID',
  secret: process.env.SESSION_SECRET,
  resave: false,
  saveUninitialized: false,
  cookie: {
    secure: true,
    httpOnly: true,
    sameSite: 'lax',
    path: '/',
    maxAge: 3600000, // 1 hour idle timeout
  },
  rolling: true, // reset maxAge on each request
}));

// Absolute timeout middleware
app.use((req, res, next) => {
  if (req.session && req.session.createdAt) {
    const absoluteMax = 86400000; // 24 hours
    if (Date.now() - req.session.createdAt > absoluteMax) {
      return req.session.destroy(() => res.redirect('/login'));
    }
  }
  next();
});
```

### 2.5 Session Invalidation on Security Events

```js
// server/routes/auth.js
app.post('/api/auth/password/change', async (req, res) => {
  const user = await db.findUser(req.session.userId);
  if (!await bcrypt.compare(req.body.oldPassword, user.passwordHash)) {
    return res.status(403).json({ error: 'Invalid password' });
  }
  user.passwordHash = await bcrypt.hash(req.body.newPassword, 12);
  await user.save();

  // Invalidate ALL sessions except current
  await db.invalidateSessions(user.id, req.session.id);
  res.json({ success: true });
});

// Detect suspicious login
app.post('/api/auth/login', async (req, res) => {
  const user = await db.verifyPassword(req.body.email, req.body.password);
  if (!user) return res.status(401).json({ error: 'Invalid credentials' });

  const ip = req.ip;
  const lastIps = await db.getRecentIps(user.id);
  if (!lastIps.includes(ip)) {
    await sendSecurityAlert(user.email, `New login from ${ip}`);
  }

  req.session.userId = user.id;
  req.session.createdAt = Date.now();
  res.json({ success: true });
});
```

---

## 3. HTTP Headers Layer

### 3.1 Complete Header Set

```js
// server/middleware/security-headers.js
module.exports = function securityHeaders(req, res, next) {
  const nonce = crypto.randomBytes(16).toString('base64');
  res.locals.cspNonce = nonce;

  // HSTS (handled by Nginx — duplicate for direct Node access)
  res.setHeader('Strict-Transport-Security', 'max-age=63072000; includeSubDomains; preload');
  res.setHeader('X-Content-Type-Options', 'nosniff');
  res.setHeader('Referrer-Policy', 'strict-origin-when-cross-origin');

  res.setHeader('Permissions-Policy', [
    'geolocation=()',
    'camera=()',
    'microphone=()',
    'payment=()',
    'usb=()',
    'local-network=()',
    'loopback-network=()',
  ].join(', '));

  res.setHeader('Cross-Origin-Resource-Policy', 'same-origin');
  res.setHeader('Cross-Origin-Opener-Policy', 'same-origin');

  // Strict CSP
  const csp = [
    "default-src 'none'",
    `script-src 'nonce-${nonce}' 'strict-dynamic' 'unsafe-inline' https:`,
    "object-src 'none'",
    "base-uri 'none'",
    "frame-ancestors 'none'",
    'upgrade-insecure-requests',
  ].join('; ');

  res.setHeader('Content-Security-Policy', csp);

  // CSP report-only for testing new directives
  res.setHeader('Content-Security-Policy-Report-Only', [
    "require-trusted-types-for 'script'",
    `report-to csp-endpoint`,
  ].join('; '));

  res.setHeader('Reporting-Endpoints', 'csp-endpoint="https://secure-app.example/api/csp-report"');

  next();
};
```

### 3.2 CSP Report Endpoint

```js
// server/routes/csp-report.js
app.post('/api/csp-report', (req, res) => {
  // Accept CSP report (application/csp-report or application/reports+json)
  const report = req.body;
  console.warn('CSP Violation:', {
    uri: report['document-uri'] || report.documentURI,
    blocked: report['blocked-uri'] || report.blockedURI,
    violated: report['violated-directive'] || report.violatedDirective,
    source: report['source-file'] || report.sourceFile,
    userAgent: req.headers['user-agent'],
    ip: req.ip,
    time: new Date().toISOString(),
  });

  // Write to structured log for SIEM/monitoring
  fs.appendFileSync(
    '/var/log/csp-violations.ndjson',
    JSON.stringify({ ...report, timestamp: new Date().toISOString(), ip: req.ip }) + '\n'
  );

  res.status(204).end();
});
```

### 3.3 Fetch Metadata Validation (Server-side CSRF)

```js
// server/middleware/fetch-metadata.js
module.exports = function fetchMetadataCheck(req, res, next) {
  // Only apply to state-changing requests
  if (['GET', 'HEAD', 'OPTIONS'].includes(req.method)) return next();

  const site = req.headers['sec-fetch-site'];
  const mode = req.headers['sec-fetch-mode'];
  const dest = req.headers['sec-fetch-dest'];

  // Allow same-origin and same-site
  if (site === 'same-origin' || site === 'same-site') return next();

  // Allow navigations from same-site (form submissions)
  if (site === 'none' && mode === 'navigate' && req.method === 'POST') return next();

  // Block all cross-site, cross-origin requests to state-changing endpoints
  res.status(403).json({ error: 'Cross-site request blocked' });
};

// Apply to API routes
app.use('/api', fetchMetadataCheck);
```

### 3.4 CORS Configuration

```js
// server/cors.js
const cors = require('cors');

const corsOptions = {
  origin: [
    'https://secure-app.example',
    'https://api.secure-app.example',
  ],
  methods: ['GET', 'HEAD', 'POST'],
  allowedHeaders: ['Content-Type', 'Authorization'],
  credentials: true,  // only when origin is specific, never '*'
  maxAge: 86400,
};

app.use('/api', cors(corsOptions));
```

---

## 4. Cookie Layer

### 4.1 Cookie Templates

```http
# Session cookie (most common)
Set-Cookie: __Host-SESSIONID=<random>; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=3600

# Long-lived preference (JS-accessible)
Set-Cookie: __Host-THEME=dark; Path=/; Secure; SameSite=Lax; Max-Age=31536000

# Cross-subdomain session (use __Secure- prefix instead)
Set-Cookie: __Secure-SESSIONID=<random>; Domain=secure-app.example; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=3600

# CHIPS (third-party use case — embedded widget)
Set-Cookie: __Host-widget_prefs=lang%3Den; SameSite=None; Secure; Path=/; Partitioned

# Strictest possible
Set-Cookie: __Host-CSRF_TOKEN=<random>; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=3600
```

### 4.2 CSRF Token Pattern (Defense in Depth)

```js
// server/middleware/csrf.js
const crypto = require('crypto');

app.use((req, res, next) => {
  // Generate CSRF token bound to session
  if (!req.session.csrfToken) {
    req.session.csrfToken = crypto.randomBytes(32).toString('hex');
  }
  res.locals.csrfToken = req.session.csrfToken;
  next();
});

// Validate CSRF on state-changing requests
function csrfProtection(req, res, next) {
  if (['GET', 'HEAD', 'OPTIONS'].includes(req.method)) return next();
  const headerToken = req.headers['x-csrf-token'];
  if (!headerToken || headerToken !== req.session.csrfToken) {
    return res.status(403).json({ error: 'Invalid CSRF token' });
  }
  next();
}

app.use('/api', csrfProtection);
```

```html
<!-- Hidden field in forms -->
<form method="POST" action="/api/profile/update">
  <input type="hidden" name="_csrf" value="{{ csrfToken }}" />
  <!-- ... -->
</form>
```

---

