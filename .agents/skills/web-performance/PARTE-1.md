# Web Performance — Complete Modern Implementation — Parte 1

[Índice](EXAMPLE.md)

---

## 1. Project Structure

```
project/
├── src/
│   ├── index.html
│   ├── css/
│   │   ├── critical.css        # Inlined in <head> (< 14KB)
│   │   └── full.css            # Loaded after paint
│   ├── js/
│   │   ├── app.js              # Main application (deferred)
│   │   ├── analytics.js        # Async, non-blocking
│   │   └── heavy-worker.js     # Web Worker for offloaded work
│   ├── img/
│   │   ├── hero.avif           # LCP image (modern format)
│   │   ├── hero@2x.avif
│   │   ├── hero.webp           # Fallback
│   │   └── hero.jpg            # Last resort fallback
│   └── fonts/
│       └── Inter.woff2
├── sw.js                       # Service Worker
├── speculation.json             # Speculation Rules (external ref)
├── favicon.ico
└── build.config.js
```

---

## 2. Complete HTML (`src/index.html`)

```html
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <meta http-equiv="Accept-CH" content="DPR,Width,Viewport-Width,Downlink,ECT,Device-Memory" />
  <title>Modern Web App</title>
  <meta name="description" content="A performance-optimized web application" />

  <!-- === Resource Hints (Critical Origins) === -->
  <link rel="preconnect" href="https://fonts.googleapis.com/" crossorigin />
  <link rel="preconnect" href="https://api.example.com" crossorigin />
  <link rel="dns-prefetch" href="https://analytics.example.com" />
  <link rel="dns-prefetch" href="https://images.example.com" />

  <!-- === Preload LCP Resource === -->
  <link
    rel="preload"
    href="/img/hero.avif"
    as="image"
    fetchpriority="high"
    media="(min-width: 600px)"
    type="image/avif"
  />

  <!-- === Preload Critical Font === -->
  <link
    rel="preload"
    href="/fonts/Inter.woff2"
    as="font"
    type="font/woff2"
    crossorigin
  />

  <!-- === Critical CSS (inlined, < 14KB) === -->
  <style>
    /* All above-the-fold styles — extracted via Critters or Penthouse at build time */
    :root {
      --font-body: 'Inter', system-ui, -apple-system, sans-serif;
      --color-primary: #0055ff;
      --color-bg: #ffffff;
    }
    html { font-family: var(--font-body); color: #111; background: var(--color-bg); }
    *, *::before, *::after { box-sizing: border-box; margin: 0; padding: 0; }
    img, video { max-width: 100%; display: block; }
    .hero { display: flex; flex-direction: column; align-items: center; padding: 2rem; }
    .hero__title { font-size: clamp(1.5rem, 4vw, 3rem); font-weight: 700; }
    .hero__image { aspect-ratio: 16 / 9; width: 100%; max-width: 1200px; height: auto; }
  </style>

  <!-- === Deferred Non-Critical CSS === -->
  <link
    rel="preload"
    href="/css/full.css"
    as="style"
    onload="this.onload=null;this.rel='stylesheet'"
    fetchpriority="low"
  />
  <noscript><link rel="stylesheet" href="/css/full.css" /></noscript>

  <!-- === Scripts (all deferred or async — never blocking) === -->
  <script defer src="/js/app.js"></script>
  <script async src="/js/analytics.js"></script>
</head>

<body>
  <!-- === LCP Element (hero section) === -->
  <section class="hero" style="content-visibility: auto">
    <h1 class="hero__title">Modern Web Performance</h1>
    <picture>
      <source type="image/avif" srcset="/img/hero.avif, /img/hero@2x.avif 2x" />
      <source type="image/webp" srcset="/img/hero.webp, /img/hero@2x.webp 2x" />
      <img
        class="hero__image"
        src="/img/hero.jpg"
        srcset="/img/hero.jpg, /img/hero@2x.jpg 2x"
        width="1200"
        height="675"
        alt="Hero banner showcasing performance metrics"
        fetchpriority="high"
        decoding="async"
      />
    </picture>
  </section>

  <!-- === Content (below the fold) === -->
  <main>
    <section style="content-visibility: auto; contain-intrinsic-size: 400px">
      <h2>Features</h2>
      <div class="card-grid">
        <article class="card">
          <img
            src="/img/feature1.webp"
            loading="lazy"
            decoding="async"
            width="400"
            height="300"
            alt="Feature 1"
          />
          <h3>Fast Loading</h3>
          <p>Optimized critical path delivers content in under 1.5s.</p>
        </article>
        <article class="card">
          <img
            src="/img/feature2.webp"
            loading="lazy"
            decoding="async"
            width="400"
            height="300"
            alt="Feature 2"
          />
          <h3>Smooth Interactions</h3>
          <p>INP below 100ms with off-main-thread processing.</p>
        </article>
      </div>
    </section>
  </main>

  <!-- === Speculation Rules (next-page prefetch) === -->
  <script type="speculationrules">
  {
    "prefetch": [{
      "source": "document",
      "where": { "href_matches": "/articles/*" },
      "eagerness": "moderate"
    }],
    "prerender": [{
      "source": "list",
      "urls": ["/most-likely-next"]
    }]
  }
  </script>

  <!-- === Service Worker Registration === -->
  <script>
  if ('serviceWorker' in navigator) {
    window.addEventListener('load', () => {
      navigator.serviceWorker.register('/sw.js');
    });
  }
  </script>
</body>
</html>
```

---

## 3. Critical CSS (`src/css/critical.css`)

```css
/* This file is inlined in <head> — keep under 14KB (compressed) */
/* Only includes styles needed for above-the-fold content */
/* Extracted automatically by Critters or Penthouse at build time */

:root {
  --font-body: 'Inter', system-ui, -apple-system, sans-serif;
  --color-primary: #0055ff;
  --color-bg: #ffffff;
  --color-text: #111111;
  --space-unit: 0.5rem;
}

html {
  font-family: var(--font-body);
  color: var(--color-text);
  background: var(--color-bg);
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
  text-rendering: optimizeLegibility;
}

@font-face {
  font-family: 'Inter';
  src: url('/fonts/Inter.woff2') format('woff2');
  font-display: swap;
  font-weight: 400 700;
}

body {
  min-height: 100dvh;
  overflow-x: hidden;
}

img {
  max-width: 100%;
  display: block;
}

.hero {
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: calc(var(--space-unit) * 4);
}

.hero__title {
  font-size: clamp(1.5rem, 4vw, 3rem);
  font-weight: 700;
  line-height: 1.2;
  margin-bottom: calc(var(--space-unit) * 2);
}

.hero__image {
  aspect-ratio: 16 / 9;
  width: 100%;
  max-width: 1200px;
  height: auto;
  border-radius: 0.5rem;
  background: #f0f0f0;
}
```

---

## 4. Full CSS (`src/css/full.css`)

```css
/* Non-critical styles — loaded after paint via preload + onload swap */

.card-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
  gap: 1.5rem;
  padding: 2rem;
}

.card {
  border: 1px solid #e0e0e0;
  border-radius: 0.75rem;
  overflow: hidden;
  transition: transform 200ms ease, box-shadow 200ms ease;
  contain: layout style paint;
}

.card:hover {
  transform: translateY(-4px);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.12);
}

.card img {
  width: 100%;
  height: auto;
}

/* Animations — only transform/opacity */
@keyframes fadeIn {
  from { opacity: 0; transform: translateY(10px); }
  to   { opacity: 1; transform: translateY(0); }
}

.hero {
  animation: fadeIn 400ms ease-out;
}
```

---

## 5. JavaScript: Main Application (`src/js/app.js`)

```js
// Deferred — runs after HTML parsing, before DOMContentLoaded

// 5a. PerformanceObserver — monitor Core Web Vitals in production
class WebVitalsReporter {
  #observer;
  #clsValue = 0;
  #inpEntries = [];

  constructor(endpoint = '/analytics') {
    this.#endpoint = endpoint;
    this.#observer = new PerformanceObserver(this.#handleEntry.bind(this));
    this.#observeAll();
  }

  #observeAll() {
    this.#observer.observe({ type: 'largest-contentful-paint', buffered: true });
    this.#observer.observe({ type: 'layout-shift', buffered: true });
    this.#observer.observe({ type: 'event', buffered: true, durationThreshold: 0 });
    this.#observer.observe({ type: 'long-animation-frame', buffered: true });
  }

  #handleEntry(list) {
    for (const entry of list.getEntries()) {
      switch (entry.entryType) {
        case 'largest-contentful-paint':
          this.#send({ lcp: entry.startTime });
          break;
        case 'layout-shift':
          if (!entry.hadRecentInput) this.#clsValue += entry.value;
          break;
        case 'event':
          if (entry.interactionId > 0) {
            this.#inpEntries.push(entry.processingStart - entry.startTime);
          }
          break;
        case 'long-animation-frame':
          for (const script of entry.scripts) {
            if (script.duration > 50) {
              this.#send({ longFrame: { url: script.sourceURL, duration: script.duration } });
            }
          }
          break;
      }
    }
  }

  #send(data) {
    if (navigator.sendBeacon) {
      navigator.sendBeacon(this.#endpoint, JSON.stringify(data));
    }
  }

  getCLS() { return this.#clsValue; }
  getINP() { return this.#inpEntries.length ? Math.max(...this.#inpEntries) : 0; }
}

// 5b. Adaptive content loading based on device capabilities
function initAdaptiveLoading() {
  const connection = navigator.connection || {};
  const deviceMemory = navigator.deviceMemory || 8;
  const isConstrained = connection.effectiveType === 'slow-2g'
    || connection.effectiveType === '2g'
    || deviceMemory <= 2;

  if (isConstrained) {
    document.documentElement.classList.add('low-performance');
    // Defer heavy features
    import('./lightweight-app.js');
  } else {
    import('./full-app.js');
  }
}

// 5c. Deferred non-critical work via requestIdleCallback
function scheduleBackgroundWork() {
  requestIdleCallback(() => {
    // Prefetch next likely page
    if ('speculationrules' in document) return;
    const links = document.querySelectorAll('a[data-prefetch]');
    for (const link of links) {
      const prefetchLink = document.createElement('link');
      prefetchLink.rel = 'prefetch';
      prefetchLink.href = link.href;
      document.head.appendChild(prefetchLink);
    }
  }, { timeout: 3000 });
}

// 5d. Yield to main thread to avoid long tasks
async function processInChunks(items, processFn, chunkSize = 5) {
  for (let i = 0; i < items.length; i += chunkSize) {
    const chunk = items.slice(i, i + chunkSize);
    for (const item of chunk) processFn(item);
    if (i + chunkSize < items.length) {
      await new Promise(r => setTimeout(r, 0));
    }
  }
}

// 5e. Event handling with passive listeners
document.addEventListener('touchstart', () => {}, { passive: true });
document.addEventListener('scroll', () => {}, { passive: true });

// 5f. Visibility change — pause heavy work when hidden
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') {
    // Flush analytics via sendBeacon
    navigator.sendBeacon('/session-end', JSON.stringify({
      duration: performance.now(),
      cls: new WebVitalsReporter().getCLS()
    }));
  }
});

// 5g. Class to batch DOM reads before writes (avoid layout thrashing)
class DOMBatch {
  #reads = [];
  #writes = [];

  read(fn) { this.#reads.push(fn); return this; }
  write(fn) { this.#writes.push(fn); return this; }

  flush() {
    const readResults = this.#reads.map(fn => fn());
    this.#writes.forEach((fn, i) => fn(readResults[i]));
    this.#reads = [];
    this.#writes = [];
  }
}

// Initialize
const vitals = new WebVitalsReporter();
initAdaptiveLoading();
scheduleBackgroundWork();
```

---

