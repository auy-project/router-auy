# Exemplo Moderno de Implementação Acessível — Parte 1

[Índice](EXEMPLO-MODERNO.md)

---

## 1. Estrutura HTML Semântica (Landmarks + Skip Link)

```html
<!DOCTYPE html>
<html lang="pt-BR">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>Minha Loja — Produtos em Destaque</title>
  <link rel="stylesheet" href="styles.css">
</head>
<body>
  <a href="#main-content" class="skip-link">Pular para conteúdo principal</a>

  <header>
    <a href="/" aria-label="Página inicial" class="logo">
      <svg aria-hidden="true" focusable="false" width="32" height="32" viewBox="0 0 32 32">
        <circle cx="16" cy="16" r="15" fill="currentColor"/>
      </svg>
      <span>Minha Loja</span>
    </a>
    <nav aria-label="Principal">
      <ul>
        <li><a href="/" aria-current="page">Home</a></li>
        <li><a href="/produtos">Produtos</a></li>
        <li><a href="/contato">Contato</a></li>
      </ul>
    </nav>
    <button aria-label="Abrir carrinho" id="cart-toggle" aria-expanded="false" aria-controls="cart-drawer">
      <svg aria-hidden="true" focusable="false" width="24" height="24" viewBox="0 0 24 24">
        <path d="M7 18c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2zM1 2v2h2l3.6 7.59L5.25 14H19v-2H7.42l.94-2H17l3-6H5.21L4.27 2H1zm16 16c-1.1 0-2 .9-2 2s.9 2 2 2 2-.9 2-2-.9-2-2-2z"/>
      </svg>
      <span class="cart-count" aria-live="polite" aria-atomic="true">0</span>
    </button>
  </header>

  <main id="main-content">
    <h1>Produtos em Destaque</h1>

    <section aria-labelledby="filter-heading">
      <h2 id="filter-heading" class="sr-only">Filtros</h2>
      <form id="filter-form" novalidate>
        <fieldset>
          <legend>Categoria</legend>
          <label>
            <input type="checkbox" name="categoria" value="eletronicos" autocomplete="off"> Eletrônicos
          </label>
          <label>
            <input type="checkbox" name="categoria" value="vestuario" autocomplete="off"> Vestuário
          </label>
        </fieldset>
        <fieldset>
          <legend>Preço</legend>
          <label for="price-min">Mínimo</label>
          <input type="number" id="price-min" name="price-min" min="0" step="10" value="0" inputmode="numeric">
          <label for="price-max">Máximo</label>
          <input type="number" id="price-max" name="price-max" min="0" step="10" value="1000" inputmode="numeric">
        </fieldset>
        <button type="submit">Filtrar</button>
      </form>
    </section>

    <section aria-labelledby="products-heading">
      <h2 id="products-heading" class="sr-only">Lista de produtos</h2>
      <div id="product-grid" role="list" aria-live="polite" aria-atomic="true" aria-label="Produtos disponíveis">
        <!-- produtos inseridos via JS -->
      </div>
    </section>

    <nav aria-label="Paginação">
      <ul role="list">
        <li><a href="?page=1" aria-label="Página 1" aria-current="page">1</a></li>
        <li><a href="?page=2" aria-label="Página 2">2</a></li>
        <li><a href="?page=3" aria-label="Página 3">3</a></li>
      </ul>
    </nav>
  </main>

  <aside id="cart-drawer" role="dialog" aria-modal="true" aria-labelledby="cart-title" inert>
    <h2 id="cart-title">Carrinho</h2>
    <button id="cart-close" aria-label="Fechar carrinho">&times;</button>
    <div role="region" aria-label="Itens no carrinho" aria-live="polite" id="cart-items">
      <p>Carrinho vazio</p>
    </div>
    <button id="checkout-btn">Finalizar compra</button>
  </aside>

  <footer>
    <p>&copy; 2025 Minha Loja. Todos os direitos reservados.</p>
  </footer>

  <div id="toast-container" aria-live="polite" aria-atomic="true"></div>

  <script type="module" src="app.js"></script>
</body>
</html>
```

---

## 2. CSS com Acessibilidade, Modos e Preferências do SO

```css
/* ============================================
   CSS Custom Properties (Tema Base)
   ============================================ */
:root {
  --color-text: #1a1a1a;
  --color-bg: #ffffff;
  --color-primary: #0055cc;
  --color-primary-hover: #003d99;
  --color-border: #ccc;
  --color-error: #cc0000;
  --color-success: #008000;
  --color-focus: #0055cc;
  --font-base: 1rem;
  --spacing-unit: 8px;
  --target-min: 44px;
}

/* ============================================
   Tema Escuro
   ============================================ */
@media (prefers-color-scheme: dark) {
  :root {
    --color-text: #e0e0e0;
    --color-bg: #121212;
    --color-primary: #8ab4f8;
    --color-primary-hover: #a8c8fa;
    --color-border: #444;
    --color-error: #ff6b6b;
    --color-success: #69db7c;
    --color-focus: #8ab4f8;
  }
}

/* ============================================
   Alto Contraste
   ============================================ */
@media (prefers-contrast: more) {
  :root {
    --color-text: #000;
    --color-bg: #fff;
    --color-primary: #0000cc;
    --color-border: #000;
    --color-error: #cc0000;
    --color-success: #006600;
  }
}

@media (prefers-contrast: more) and (prefers-color-scheme: dark) {
  :root {
    --color-text: #fff;
    --color-bg: #000;
    --color-primary: #6699ff;
    --color-border: #fff;
  }
}

/* ============================================
   Cores Forçadas (Windows High Contrast)
   ============================================ */
@media (forced-colors: active) {
  :root {
    --color-text: CanvasText;
    --color-bg: Canvas;
    --color-primary: LinkText;
    --color-border: ButtonText;
    --color-error: CanvasText;
    --color-focus: Highlight;
  }

  *:focus-visible {
    outline: 3px solid Highlight;
    outline-offset: 2px;
  }

  .card, button, input, select, textarea {
    border: 1px solid ButtonText;
    background: Canvas;
    color: CanvasText;
  }

  .card {
    forced-color-adjust: none;
  }
}

/* ============================================
   Movimento Reduzido
   ============================================ */
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
    scroll-behavior: auto !important;
  }

  .card:hover {
    transform: none;
  }
}

@media (prefers-reduced-transparency: reduce) {
  .glass-panel {
    background: rgba(255, 255, 255, 0.95);
    backdrop-filter: none;
  }
}

/* ============================================
   Skip Link
   ============================================ */
.skip-link {
  position: absolute;
  top: -100%;
  left: var(--spacing-unit);
  padding: var(--spacing-unit) calc(var(--spacing-unit) * 2);
  background: var(--color-primary);
  color: var(--color-bg);
  z-index: 1000;
  font-weight: 600;
}

.skip-link:focus {
  top: var(--spacing-unit);
}

/* ============================================
   Foco Visível
   ============================================ */
*:focus-visible {
  outline: 3px solid var(--color-focus);
  outline-offset: 2px;
}

/* ============================================
   Screen Reader Only
   ============================================ */
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

/* ============================================
   Layout Base
   ============================================ */
body {
  font-family: system-ui, -apple-system, sans-serif;
  font-size: var(--font-base);
  line-height: 1.5;
  color: var(--color-text);
  background: var(--color-bg);
  margin: 0;
}

header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: calc(var(--spacing-unit) * 2);
  border-bottom: 1px solid var(--color-border);
}

.logo {
  display: flex;
  align-items: center;
  gap: var(--spacing-unit);
  text-decoration: none;
  color: var(--color-text);
  font-weight: 700;
  font-size: 1.25rem;
}

nav ul {
  display: flex;
  gap: calc(var(--spacing-unit) * 2);
  list-style: none;
  padding: 0;
}

nav a {
  color: var(--color-primary);
  text-decoration: underline;
  padding: var(--spacing-unit);
  min-height: var(--target-min);
  display: inline-flex;
  align-items: center;
}

nav a[aria-current="page"] {
  font-weight: 700;
  text-decoration: none;
}

/* ============================================
   Botões
   ============================================ */
button {
  min-height: var(--target-min);
  min-width: var(--target-min);
  padding: var(--spacing-unit) calc(var(--spacing-unit) * 2);
  cursor: pointer;
  border: 1px solid var(--color-primary);
  background: var(--color-primary);
  color: var(--color-bg);
  font-size: var(--font-base);
  border-radius: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--spacing-unit);
}

button:hover {
  background: var(--color-primary-hover);
}

/* ============================================
   Product Grid
   ============================================ */
#product-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
  gap: calc(var(--spacing-unit) * 2);
  margin: calc(var(--spacing-unit) * 2) 0;
}

.card {
  border: 1px solid var(--color-border);
  border-radius: 8px;
  padding: calc(var(--spacing-unit) * 2);
  transition: transform 0.2s ease, box-shadow 0.2s ease;
}

.card:hover {
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.1);
}

.card h3 {
  margin: 0 0 var(--spacing-unit);
  font-size: 1.125rem;
}

.card .price {
  font-weight: 700;
  color: var(--color-primary);
  margin: var(--spacing-unit) 0;
}

/* ============================================
   Formulários
   ============================================ */
fieldset {
  border: 1px solid var(--color-border);
  border-radius: 4px;
  padding: calc(var(--spacing-unit) * 2);
  margin-bottom: calc(var(--spacing-unit) * 2);
}

legend {
  font-weight: 600;
  padding: 0 var(--spacing-unit);
}

label {
  display: block;
  margin-bottom: var(--spacing-unit);
  font-weight: 500;
}

input, select, textarea {
  font-size: var(--font-base);
  padding: var(--spacing-unit);
  border: 1px solid var(--color-border);
  border-radius: 4px;
  background: var(--color-bg);
  color: var(--color-text);
  min-height: var(--target-min);
}

input[aria-invalid="true"] {
  border-color: var(--color-error);
  border-width: 2px;
}

.error-message {
  color: var(--color-error);
  font-size: 0.875rem;
  margin-top: 4px;
}

/* ============================================
   Carrinho (Dialog)
   ============================================ */
#cart-drawer {
  position: fixed;
  top: 0;
  right: 0;
  width: 360px;
  height: 100%;
  background: var(--color-bg);
  border-left: 1px solid var(--color-border);
  padding: calc(var(--spacing-unit) * 2);
  display: flex;
  flex-direction: column;
  z-index: 500;
}

#cart-drawer[inert] {
  display: none;
}
```

---

