# PWA Moderno — Exemplo de Implementação Completa — Parte 2

[Índice](EXAMPLE.md)

---

## 4. app.js — Main Thread com Feature Detection e Todas as APIs

```js
"use strict";

// --- Register Service Worker ---
if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js");
}

// --- DOM Refs ---
const statusEl = document.getElementById("status-message");
const installBtn = document.getElementById("install-btn");
const shareBtn = document.getElementById("share-btn");
const noteForm = document.getElementById("note-form");
const noteInput = document.getElementById("note-input");
const noteList = document.getElementById("note-list");

// --- Detect Display Mode ---
const displayMode = window.matchMedia("(display-mode: standalone)").matches
  ? "standalone"
  : "browser";
statusEl.textContent = `Running in ${displayMode} mode`;

// --- Custom Install Button (Chromium) ---
let installPrompt = null;

window.addEventListener("beforeinstallprompt", (event) => {
  event.preventDefault();
  installPrompt = event;
  installBtn.hidden = false;
});

installBtn.addEventListener("click", async () => {
  if (!installPrompt) return;
  const result = await installPrompt.prompt();
  console.log(`Install outcome: ${result.outcome}`);
  installPrompt = null;
  installBtn.hidden = true;
});

window.addEventListener("appinstalled", () => {
  installPrompt = null;
  installBtn.hidden = true;
  statusEl.textContent = "App installed";
});

// --- Web Share API ---
if (navigator.share) {
  shareBtn.hidden = false;
  shareBtn.addEventListener("click", async () => {
    try {
      await navigator.share({
        title: "ModerApp",
        text: "Check out ModerApp — a modern PWA!",
        url: "https://moderapp.example.com",
      });
    } catch {
      // User cancelled
    }
  });
}

// --- App Badge ---
async function updateBadge(count) {
  if (navigator.setAppBadge) {
    await navigator.setAppBadge(count);
  }
}
async function clearBadge() {
  if (navigator.clearAppBadge) {
    await navigator.clearAppBadge();
  }
}

// --- File Handlers (launchQueue) ---
if ("launchQueue" in window) {
  launchQueue.setConsumer(async (launchParams) => {
    for (const handle of launchParams.files) {
      const file = await handle.getFile();
      const text = await file.text();
      noteInput.value = `[Imported] ${file.name}\n${text}`;
    }
  });
}

// --- Notes CRUD with IndexedDB ---
async function openDB() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open("ModerApp", 1);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains("notes")) {
        db.createObjectStore("notes", { autoIncrement: true });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function getAllNotes() {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("notes", "readonly");
    const req = tx.objectStore("notes").getAll();
    req.onsuccess = () => resolve(req.result || []);
    req.onerror = () => reject(req.error);
  });
}

async function addNote(text) {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("notes", "readwrite");
    const req = tx.objectStore("notes").add({
      text,
      createdAt: new Date().toISOString(),
      pending: navigator.onLine === false,
    });
    req.onsuccess = () => resolve();
    req.onerror = () => reject(req.error);
  });
}

async function renderNotes() {
  const notes = await getAllNotes();
  noteList.innerHTML = notes
    .map((n, i) => `<li>${n.text} <small>${new Date(n.createdAt).toLocaleString()}</small></li>`)
    .join("");
  updateBadge(notes.length);
}

noteForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  const text = noteInput.value.trim();
  if (!text) return;

  await addNote(text);
  noteInput.value = "";
  await renderNotes();

  // Register background sync if offline
  if (!navigator.onLine && "serviceWorker" in navigator) {
    const sw = await navigator.serviceWorker.ready;
    try {
      await sw.sync.register("sync-notes");
    } catch {
      // Sync registration failed — data is safely in IndexedDB
    }
  }
});

// --- Periodic Background Sync Registration ---
async function registerPeriodicSync() {
  if (!("periodicSync" in navigator.serviceWorker)) return;
  const sw = await navigator.serviceWorker.ready;
  try {
    await sw.periodicSync.register("update-content", {
      minInterval: 24 * 60 * 60 * 1000,
    });
  } catch {
    // Permission denied or not supported
  }
}

// --- Push Subscription ---
async function subscribeToPush(serverPublicKey) {
  if (!("PushManager" in window)) return;
  const sw = await navigator.serviceWorker.ready;
  try {
    const subscription = await sw.pushManager.subscribe({
      userVisibleOnly: true,
      applicationServerKey: urlBase64ToUint8Array(serverPublicKey),
    });
    await fetch("/api/push/subscribe", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(subscription),
    });
  } catch {
    // Permission denied
  }
}

function urlBase64ToUint8Array(base64) {
  const padding = "=".repeat((4 - (base64.length % 4)) % 4);
  const b64 = (base64 + padding).replace(/-/g, "+").replace(/_/g, "/");
  const raw = atob(b64);
  return Uint8Array.from(raw, (c) => c.charCodeAt(0));
}

// --- Register Background Fetch ---
async function downloadFile(urls, title) {
  if (!("backgroundFetch" in navigator.serviceWorker)) return;
  const sw = await navigator.serviceWorker.ready;
  try {
    await sw.backgroundFetch.fetch("download", urls, {
      title,
      icons: [{ src: "/icons/icon-192.png", sizes: "192x192" }],
    });
  } catch {
    // Not supported or denied
  }
}

// --- Online/Offline Detection ---
window.addEventListener("online", () => {
  statusEl.textContent = `Online — ${displayMode} mode`;
});
window.addEventListener("offline", () => {
  statusEl.textContent = `Offline — ${displayMode} mode`;
});

// --- Init ---
renderNotes();
registerPeriodicSync();
```

---

## 5. style.css — Design Responsivo com Suporte a Temas

```css
:root {
  color-scheme: light dark;
  --bg: #ffffff;
  --bg-secondary: #f5f5f5;
  --text: #1a1a1a;
  --text-secondary: #555555;
  --accent: #3367d6;
  --accent-hover: #2850a7;
  --border: #dddddd;
  --radius: 8px;
}

@media (prefers-color-scheme: dark) {
  :root {
    --bg: #1a1a2e;
    --bg-secondary: #16213e;
    --text: #e0e0e0;
    --text-secondary: #a0a0a0;
    --accent: #5b8def;
    --accent-hover: #7aa3f0;
    --border: #2a2a4a;
  }
}

* { box-sizing: border-box; margin: 0; padding: 0; }

body {
  font-family: system-ui, -apple-system, sans-serif;
  background: var(--bg);
  color: var(--text);
  line-height: 1.6;
  padding: 1rem;
  max-width: 48rem;
  margin: 0 auto;
}

header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 0.5rem;
  padding-bottom: 1rem;
  border-bottom: 1px solid var(--border);
  margin-bottom: 1.5rem;
}

nav { display: flex; gap: 1rem; }
nav a { color: var(--accent); text-decoration: none; }
nav a[aria-current] { font-weight: 700; text-decoration: underline; }

section { margin-bottom: 2rem; }
h2 { margin-bottom: 0.75rem; color: var(--accent); }

.input-row { display: flex; gap: 0.5rem; }
input[type="text"] {
  flex: 1;
  padding: 0.5rem;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--bg-secondary);
  color: var(--text);
  font-size: 1rem;
}

button {
  background: var(--accent);
  color: #ffffff;
  border: none;
  padding: 0.5rem 1.25rem;
  border-radius: var(--radius);
  font-size: 1rem;
  cursor: pointer;
  transition: background 0.2s;
}
button:hover { background: var(--accent-hover); }
button[hidden] { display: none; }

ul { list-style: none; padding: 0; }
li {
  padding: 0.5rem 0.75rem;
  background: var(--bg-secondary);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  margin-bottom: 0.5rem;
}
li small { color: var(--text-secondary); font-size: 0.75rem; }

footer {
  margin-top: 2rem;
  padding-top: 1rem;
  border-top: 1px solid var(--border);
  font-size: 0.85rem;
  color: var(--text-secondary);
}

/* Standalone mode adjustment */
@media (display-mode: standalone) {
  body { padding-top: 2rem; }
  header { border-bottom-width: 2px; }
}
```

---

## 6. offline.html — Página Offline Customizada

```html
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Offline — ModerApp</title>
  <link rel="stylesheet" href="style.css" />
</head>
<body>
  <main style="text-align:center;padding:4rem 1rem;">
    <h1>You're offline</h1>
    <p>Some features may be limited until you reconnect.</p>
    <p>Your notes are safely stored and will sync when you're back online.</p>
    <button onclick="window.location.reload()">Try again</button>
  </main>
</body>
</html>
```

---

## 7. .well-known/web-app-origin-association

```json
{
  "https://moderapp.example.com": {
    "scope": "/"
  },
  "https://beta.moderapp.example.com": {
    "scope": "/"
  }
}
```

---

## Mapa: O Que Cada Boa Prática do Guia Este Exemplo Cobre

| # | Boa Prática | Onde |
|---|---|---|
| 01 | Progressive Enhancement | HTML funcional sem JS (index.html) |
| 02 | HTTPS requirement | Todas as URLs usam `https://` |
| 03 | Manifest mínimo (name, icons, start_url, display) | manifest.json |
| 04 | `prefer_related_applications: false` | manifest.json |
| 05 | Ícones 192px + 512px + maskable | manifest.json "icons" |
| 06 | `display_override` para desktop | manifest.json |
| 07 | `screenshots` para Android install prompt | manifest.json |
| 08 | `shortcuts` para menu de contexto | manifest.json |
| 09 | `share_target` (receber compartilhamento) | manifest.json + sw.js handleShareTarget |
| 10 | `file_handlers` (abrir arquivos do SO) | manifest.json + app.js launchQueue |
| 11 | `protocol_handlers` | manifest.json |
| 12 | `scope_extensions` (múltiplos domínios) | manifest.json + .well-known |
| 13 | `launch_handler` (focus-existing) | manifest.json |
| 14 | Localização do manifest (`*_localized`) | manifest.json |
| 15 | SW com versionamento | sw.js VERSION/CACHE_NAME |
| 16 | Precaching no install | sw.js install event |
| 17 | Limpeza de cache no activate | sw.js activate event |
| 18 | `clients.claim()` no activate | sw.js |
| 19 | `skipWaiting()` no install | sw.js |
| 20 | Cache-first para assets estáticos | sw.js cacheFirst |
| 21 | Stale-while-revalidate para imagens | sw.js staleWhileRevalidate |
| 22 | Network-first para API calls | sw.js networkFirst |
| 23 | Página offline customizada | sw.js navStrategy fallback + offline.html |
| 24 | Filtrar POST / não interceptar | sw.js fetch check `request.method !== "GET"` |
| 25 | `response.clone()` antes de cache.put | sw.js todas as estratégias |
| 26 | Background Sync para ações pendentes | sw.js sync event + app.js sync.register |
| 27 | Periodic Background Sync | sw.js periodicsync + app.js registerPeriodicSync |
| 28 | Push notifications com VAPID | sw.js push + notificationclick |
| 29 | Background Fetch para downloads grandes | sw.js backgroundfetch* + app.js downloadFile |
| 30 | Badging API (app badge) | app.js updateBadge/clearBadge |
| 31 | Web Share API | app.js shareBtn |
| 32 | `beforeinstallprompt` customizado | app.js installBtn |
| 33 | Feature detection em todas as APIs | app.js checks: if ("serviceWorker" in navigator), etc. |
| 34 | `prefers-color-scheme` (tema claro/escuro) | style.css @media + index.html meta theme-color |
| 35 | `system-ui` font-family | style.css |
| 36 | HTML semântico + ARIA | index.html `<nav>`, `aria-label`, `aria-current` |
| 37 | Deep links para cada view | start_url "/", shortcuts URLs |
| 38 | Offline detection na UI | app.js online/offline listeners |
| 39 | IndexedDB para dados offline | app.js + sw.js openNotesDB |
| 40 | `name_localized` + `description_localized` | manifest.json |

---

## Comandos de Desenvolvimento

```bash
# Servir localmente com HTTPS (recomendado)
npx serve . --ssl-cert ./cert.pem --ssl-key ./key.pem -p 443

# Ou via localhost (tratado como seguro)
python3 -m http.server 8080

# Validar manifest
npx pwa-validator manifest.json

# Build para production
# Use workbox-cli ou vite-plugin-pwa para automatizar precaching
```
