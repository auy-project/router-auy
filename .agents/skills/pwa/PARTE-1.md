# PWA Moderno — Exemplo de Implementação Completa — Parte 1

[Índice](EXAMPLE.md)

---

## Estrutura de Arquivos

```
moderapp/
├── index.html
├── offline.html
├── manifest.json
├── sw.js
├── app.js
├── style.css
├── icons/
│   ├── icon-192.png
│   ├── icon-512.png
│   ├── icon.svg
│   ├── badge.png
│   ├── maskable-192.png
│   └── maskable-512.png
├── screenshots/
│   ├── home-narrow.png
│   └── home-wide.png
└── .well-known/
    └── web-app-origin-association
```

---

## 1. index.html — Shell Semântico e Acessível

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <meta name="theme-color" content="#3367d6" media="(prefers-color-scheme: light)" />
  <meta name="theme-color" content="#1a1a2e" media="(prefers-color-scheme: dark)" />
  <meta name="description" content="ModerApp — a modern PWA reference implementation" />
  <title>ModerApp</title>

  <link rel="manifest" href="manifest.json" />
  <link rel="icon" href="icons/icon.svg" sizes="any" type="image/svg+xml" />
  <link rel="icon" href="icons/icon-192.png" sizes="192x192" type="image/png" />
  <link rel="apple-touch-icon" href="icons/icon-192.png" />
  <link rel="stylesheet" href="style.css" />
</head>
<body>
  <header>
    <h1>ModerApp</h1>
    <nav aria-label="Main navigation">
      <a href="/" aria-current="page">Home</a>
      <a href="/notes">Notes</a>
      <a href="/settings">Settings</a>
    </nav>
  </header>

  <main>
    <section aria-labelledby="welcome-heading">
      <h2 id="welcome-heading">Welcome</h2>
      <p id="status-message">Loading...</p>
      <form id="note-form">
        <label for="note-input">New note</label>
        <div class="input-row">
          <input type="text" id="note-input" required placeholder="Write something..." />
          <button type="submit" aria-label="Save note">Save</button>
        </div>
      </form>
      <ul id="note-list" aria-label="Saved notes"></ul>
    </section>

    <section aria-labelledby="install-heading">
      <h2 id="install-heading">App</h2>
      <button id="install-btn" hidden>Install App</button>
      <button id="share-btn" hidden>Share</button>
    </section>
  </main>

  <footer>
    <p>&copy; 2026 ModerApp — powered by modern PWA standards</p>
  </footer>

  <script src="app.js" defer></script>
</body>
</html>
```

---

## 2. manifest.json — Completo com Todos os Membros Modernos

```json
{
  "id": "https://moderapp.example.com",
  "name": "ModerApp — Modern PWA Reference",
  "short_name": "ModerApp",
  "description": "A production-quality PWA demonstrating all modern web app manifest features and best practices.",
  "start_url": "/",
  "scope": "/",
  "display": "standalone",
  "display_override": ["window-controls-overlay", "standalone"],
  "orientation": "any",
  "theme_color": "#3367d6",
  "background_color": "#ffffff",
  "categories": ["productivity", "utilities"],

  "name_localized": {
    "pt-BR": "ModerApp — Referência PWA Moderna",
    "fr": "ModerApp — Référence PWA Moderne",
    "de": "ModerApp — Moderne PWA-Referenz",
    "ja": "ModerApp — モダンPWAリファレンス"
  },
  "short_name_localized": {
    "pt-BR": "ModerApp",
    "fr": "ModerApp",
    "de": "ModerApp",
    "ja": "ModerApp"
  },
  "description_localized": {
    "pt-BR": "Um PWA de qualidade de produção demonstrando todos os recursos modernos do manifesto.",
    "fr": "Un PWA de qualité de production démontrant toutes les fonctionnalités modernes du manifeste.",
    "de": "Eine produktionsreife PWA, die alle modernen Manifestfunktionen demonstriert.",
    "ja": "最新のマニフェスト機能を実演するプロダクション品質のPWA。"
  },

  "icons": [
    { "src": "icons/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any" },
    { "src": "icons/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any" },
    { "src": "icons/maskable-192.png", "sizes": "192x192", "type": "image/png", "purpose": "maskable" },
    { "src": "icons/maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" },
    { "src": "icons/icon.svg", "sizes": "any", "type": "image/svg+xml", "purpose": "any" }
  ],
  "icons_localized": {
    "ja": [
      { "src": "icons/l10n/ja/icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any" },
      { "src": "icons/l10n/ja/icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any" }
    ]
  },

  "screenshots": [
    { "src": "screenshots/home-narrow.png", "sizes": "1080x1920", "type": "image/png", "form_factor": "narrow", "label": "ModerApp home screen on mobile" },
    { "src": "screenshots/home-wide.png", "sizes": "1920x1080", "type": "image/png", "form_factor": "wide", "label": "ModerApp home screen on desktop" }
  ],

  "shortcuts": [
    {
      "name": "New Note",
      "short_name": "New",
      "description": "Create a new note",
      "url": "/notes/new",
      "icons": [{ "src": "icons/icon-192.png", "sizes": "192x192" }]
    },
    {
      "name": "Settings",
      "short_name": "Settings",
      "description": "Open app settings",
      "url": "/settings",
      "icons": [{ "src": "icons/icon-192.png", "sizes": "192x192" }]
    }
  ],

  "share_target": {
    "action": "/handle-share",
    "method": "GET",
    "params": {
      "title": "title",
      "text": "text",
      "url": "url"
    }
  },

  "file_handlers": [
    {
      "action": "/",
      "accept": { "text/plain": [".txt", ".md"], "image/png": [".png"] }
    }
  ],

  "protocol_handlers": [
    { "protocol": "mailto", "url": "/handle-mail?to=%s" }
  ],

  "scope_extensions": [
    { "type": "origin", "origin": "https://help.moderapp.example.com" },
    { "type": "origin", "origin": "https://api.moderapp.example.com" }
  ],

  "launch_handler": {
    "client_mode": "focus-existing"
  },

  "prefer_related_applications": false
}
```

---

## 3. sw.js — Service Worker Robusto com Todas as Estratégias

```js
const VERSION = "v2";
const CACHE_NAME = `moderapp-${VERSION}`;

const PRECACHE_RESOURCES = [
  "/",
  "/index.html",
  "/offline.html",
  "/style.css",
  "/app.js",
  "/manifest.json",
  "/icons/icon-192.png",
  "/icons/icon-512.png",
];

const RUNTIME_CACHE = "moderapp-runtime";

// Install — Precaching
self.addEventListener("install", (event) => {
  self.skipWaiting();
  event.waitUntil(
    (async () => {
      const cache = await caches.open(CACHE_NAME);
      await cache.addAll(PRECACHE_RESOURCES);
    })()
  );
});

// Activate — Cleanup old caches + take control
self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      const names = await caches.keys();
      await Promise.all(
        names.map((name) => {
          if (!name.startsWith("moderapp-")) return;
          if (name !== CACHE_NAME) return caches.delete(name);
        })
      );
      await clients.claim();
    })()
  );
});

// Fetch — Multi-strategy routing
self.addEventListener("fetch", (event) => {
  const { request } = event;
  const url = new URL(request.url);

  // Never intercept non-GET or cross-origin
  if (request.method !== "GET") return;
  if (url.origin !== location.origin) return;

  // Handle share target POST
  if (request.method === "POST" && url.pathname === "/handle-share") {
    event.respondWith(handleShareTarget(request));
    return;
  }

  // Route by destination
  if (request.destination === "document") {
    event.respondWith(navStrategy(request));
    return;
  }

  if (request.destination === "style" || request.destination === "script" || request.destination === "font") {
    event.respondWith(cacheFirst(request));
    return;
  }

  if (request.destination === "image") {
    event.respondWith(staleWhileRevalidate(request));
    return;
  }

  // API calls — network first
  if (url.pathname.startsWith("/api/")) {
    event.respondWith(networkFirst(request));
    return;
  }
});

// --- Caching Strategies ---

async function cacheFirst(request) {
  const cached = await caches.match(request);
  if (cached) return cached;

  try {
    const response = await fetch(request);
    if (response.ok) {
      const cache = await caches.open(CACHE_NAME);
      cache.put(request, response.clone());
    }
    return response;
  } catch {
    return new Response("Resource unavailable", { status: 503 });
  }
}

async function staleWhileRevalidate(request) {
  const cached = await caches.match(request);
  const fetchPromise = fetch(request).then(async (response) => {
    if (response.ok) {
      const cache = await caches.open(RUNTIME_CACHE);
      cache.put(request, response.clone());
    }
    return response;
  });
  return cached || (await fetchPromise);
}

async function networkFirst(request) {
  try {
    const response = await fetch(request);
    if (response.ok) {
      const cache = await caches.open(RUNTIME_CACHE);
      cache.put(request, response.clone());
    }
    return response;
  } catch {
    const cached = await caches.match(request);
    return cached || new Response("Offline", { status: 503 });
  }
}

async function navStrategy(request) {
  const cached = await caches.match(request);
  if (cached) return cached;

  try {
    const response = await fetch(request);
    if (response.ok) {
      const cache = await caches.open(CACHE_NAME);
      cache.put(request, response.clone());
    }
    return response;
  } catch {
    const offline = await caches.match("/offline.html");
    return offline || new Response("Offline", { status: 503 });
  }
}

// Share Target Handler
async function handleShareTarget(request) {
  const formData = await request.formData();
  const text = formData.get("text") || "";
  const title = formData.get("title") || "";
  const url = formData.get("url") || "";

  const db = await openNotesDB();
  await db.add("notes", { title, text, url, createdAt: new Date().toISOString() });

  return Response.redirect("/", 303);
}

// Simple IndexedDB wrapper (minimal)
function openNotesDB() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open("ModerApp", 1);
    req.onupgradeneeded = () => {
      req.result.createObjectStore("notes", { autoIncrement: true });
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

// --- Background Sync ---
self.addEventListener("sync", (event) => {
  if (event.tag === "sync-notes") {
    event.waitUntil(syncPendingNotes());
  }
});

async function syncPendingNotes() {
  const db = await openNotesDB();
  const tx = db.transaction("notes", "readwrite");
  const store = tx.objectStore("notes");
  const all = await store.getAll();
  for (const note of all) {
    if (note.pending) {
      try {
        await fetch("/api/notes", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(note),
        });
        store.delete(note.id);
      } catch {
        // Will retry on next sync event
      }
    }
  }
}

// --- Periodic Background Sync ---
self.addEventListener("periodicsync", (event) => {
  if (event.tag === "update-content") {
    event.waitUntil(
      (async () => {
        const cache = await caches.open(RUNTIME_CACHE);
        const response = await fetch("/api/latest");
        if (response.ok) {
          cache.put("/api/latest", response.clone());
        }
      })()
    );
  }
});

// --- Push Notifications ---
self.addEventListener("push", (event) => {
  let data = { title: "ModerApp", body: "Something new!" };
  try {
    data = event.data.json();
  } catch {}

  event.waitUntil(
    self.registration.showNotification(data.title, {
      body: data.body,
      icon: "/icons/icon-192.png",
      badge: "/icons/badge.png",
      tag: data.tag || "default",
      data: { url: data.url || "/" },
      actions: [
        { action: "open", title: "Open" },
        { action: "dismiss", title: "Dismiss" },
      ],
    })
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  if (event.action === "open") {
    clients.openWindow(event.notification.data.url);
  }
});

// --- Background Fetch ---
self.addEventListener("backgroundfetchsuccess", (event) => {
  event.waitUntil(
    (async () => {
      const records = await event.registration.matchAll();
      const cache = await caches.open("downloads");
      for (const record of records) {
        const response = await record.responseReady;
        cache.put(record.request, response.clone());
      }
      event.updateUI({ title: "Download complete!" });
    })()
  );
});

self.addEventListener("backgroundfetchclick", (event) => {
  clients.openWindow("/downloads");
});
```

---

