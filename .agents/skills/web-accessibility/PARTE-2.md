# Exemplo Moderno de Implementação Acessível — Parte 2

[Índice](EXEMPLO-MODERNO.md)

---

## 3. JavaScript Modular com Acessibilidade

```javascript
// app.js — Módulo principal de acessibilidade

/* ============================================
   CONSTANTES
   ============================================ */
const SELECTORS = {
  skipLink: '.skip-link',
  productGrid: '#product-grid',
  cartToggle: '#cart-toggle',
  cartDrawer: '#cart-drawer',
  cartClose: '#cart-close',
  cartItems: '#cart-items',
  cartCount: '.cart-count',
  filterForm: '#filter-form',
  toastContainer: '#toast-container',
}

const KEYS = {
  ENTER: 'Enter',
  SPACE: ' ',
  ESCAPE: 'Escape',
}

/* ============================================
   ESTADO GLOBAL
   ============================================ */
let previousFocus = null

/* ============================================
   UTILITÁRIOS
   ============================================ */
function qs(sel, ctx = document) { return ctx.querySelector(sel) }
function qsa(sel, ctx = document) { return [...ctx.querySelectorAll(sel)] }

function createElement(tag, attrs = {}, children = []) {
  const el = document.createElement(tag)
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'className') el.className = v
    else if (k.startsWith('data')) el.dataset[k.slice(5).toLowerCase()] = v
    else el.setAttribute(k, v)
  }
  for (const child of children) {
    el.append(typeof child === 'string' ? document.createTextNode(child) : child)
  }
  return el
}

function announce(message, priority = 'polite') {
  const container = qs(SELECTORS.toastContainer)
  const toast = createElement('div', { role: 'status', 'aria-live': priority })
  toast.textContent = message
  container.append(toast)
  setTimeout(() => toast.remove(), 6000)
}

/* ============================================
   PRODUTOS — DADOS MOCK
   ============================================ */
const products = [
  { id: 1, name: 'Notebook Pro', category: 'eletronicos', price: 4999 },
  { id: 2, name: 'Mouse Wireless', category: 'eletronicos', price: 199 },
  { id: 3, name: 'Camiseta Algodão', category: 'vestuario', price: 89 },
  { id: 4, name: 'Teclado Mecânico', category: 'eletronicos', price: 349 },
  { id: 5, name: 'Calça Jeans', category: 'vestuario', price: 199 },
  { id: 6, name: 'Fone Bluetooth', category: 'eletronicos', price: 299 },
]

let cart = []
let filteredProducts = [...products]

/* ============================================
   RENDER: GRADE DE PRODUTOS
   ============================================ */
function renderProducts(list) {
  const grid = qs(SELECTORS.productGrid)
  const previousCount = grid.childElementCount

  grid.innerHTML = ''

  if (list.length === 0) {
    grid.append(createElement('p', {}, ['Nenhum produto encontrado.']))
    return
  }

  for (const product of list) {
    const card = createElement('div', {
      role: 'listitem',
      className: 'card',
    }, [
      createElement('h3', {}, [product.name]),
      createElement('p', { className: 'price' }, [
        `R$ ${product.price.toFixed(2)}`,
      ]),
      createElement('button', {
        'data-product-id': product.id,
        'aria-label': `Adicionar ${product.name} ao carrinho`,
        className: 'add-to-cart',
      }, ['Adicionar ao carrinho']),
    ])
    grid.append(card)
  }

  // Só anuncia se o conteúdo mudou
  if (previousCount > 0 || list.length > 0) {
    announce(`${list.length} produto${list.length !== 1 ? 's' : ''} encontrado${list.length !== 1 ? 's' : ''}`)
  }
}

/* ============================================
   CARRINHO — DRAWER COM FOCUS TRAP + inert
   ============================================ */
function openCart() {
  const drawer = qs(SELECTORS.cartDrawer)
  const toggle = qs(SELECTORS.cartToggle)

  previousFocus = document.activeElement

  // Remove inert para tornar interativo
  drawer.removeAttribute('inert')
  drawer.setAttribute('aria-modal', 'true')
  toggle.setAttribute('aria-expanded', 'true')

  renderCartItems()

  // Focus trap: foca no título ou primeiro botão
  const firstFocusable = qs('button, input, a, [tabindex]:not([tabindex="-1"])', drawer)
  if (firstFocusable) firstFocusable.focus()
}

function closeCart() {
  const drawer = qs(SELECTORS.cartDrawer)
  const toggle = qs(SELECTORS.cartToggle)

  drawer.setAttribute('inert', '')
  drawer.removeAttribute('aria-modal')
  toggle.setAttribute('aria-expanded', 'false')

  // Restaura foco
  if (previousFocus && document.contains(previousFocus)) {
    previousFocus.focus()
  }
}

function renderCartItems() {
  const container = qs(SELECTORS.cartItems)

  if (cart.length === 0) {
    container.innerHTML = '<p>Carrinho vazio</p>'
    return
  }

  const list = createElement('ul', { role: 'list', 'aria-label': 'Itens no carrinho' })

  for (const item of cart) {
    const li = createElement('li', {}, [
      document.createTextNode(`${item.name} — R$ ${item.price.toFixed(2)}`),
      createElement('button', {
        'data-product-id': item.id,
        'aria-label': `Remover ${item.name} do carrinho`,
        className: 'remove-from-cart',
      }, ['Remover']),
    ])
    list.append(li)
  }

  const total = cart.reduce((sum, item) => sum + item.price, 0)
  container.innerHTML = ''
  container.append(list)
  container.append(createElement('p', { className: 'cart-total' }, [
    `Total: R$ ${total.toFixed(2)}`,
  ]))
}

function updateCartCount() {
  const el = qs(SELECTORS.cartCount)
  el.textContent = cart.length
}

/* ============================================
   TOAST / NOTIFICAÇÃO
   ============================================ */
function showToast(message, type = 'success') {
  const container = qs(SELECTORS.toastContainer)
  const toast = createElement('div', {
    role: 'status',
    className: `toast toast-${type}`,
  }, [message])
  container.append(toast)
  setTimeout(() => {
    toast.remove()
  }, 4000)
}

/* ============================================
   EVENT LISTENERS
   ============================================ */

// Filtro de produtos
qs(SELECTORS.filterForm).addEventListener('submit', (e) => {
  e.preventDefault()
  const formData = new FormData(e.target)
  const selectedCategories = formData.getAll('categoria')
  const minPrice = Number(formData.get('price-min')) || 0
  const maxPrice = Number(formData.get('price-max')) || Infinity

  filteredProducts = products.filter((p) => {
    const matchesCategory = selectedCategories.length === 0
      || selectedCategories.includes(p.category)
    const matchesPrice = p.price >= minPrice && p.price <= maxPrice
    return matchesCategory && matchesPrice
  })

  renderProducts(filteredProducts)
})

// Abrir/fechar carrinho
qs(SELECTORS.cartToggle).addEventListener('click', () => {
  const drawer = qs(SELECTORS.cartDrawer)
  const isOpen = !drawer.hasAttribute('inert')
  if (isOpen) closeCart()
  else openCart()
})

qs(SELECTORS.cartClose).addEventListener('click', closeCart)

// Fechar carrinho com Escape
qs(SELECTORS.cartDrawer).addEventListener('keydown', (e) => {
  if (e.key === KEYS.ESCAPE) {
    closeCart()
  }
})

// Focus trap no carrinho
qs(SELECTORS.cartDrawer).addEventListener('keydown', (e) => {
  if (e.key !== 'Tab') return

  const focusable = qsa(
    'button:not([disabled]), input:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])',
    qs(SELECTORS.cartDrawer)
  )
  if (focusable.length === 0) return

  const first = focusable[0]
  const last = focusable[focusable.length - 1]

  if (e.shiftKey && document.activeElement === first) {
    e.preventDefault()
    last.focus()
  } else if (!e.shiftKey && document.activeElement === last) {
    e.preventDefault()
    first.focus()
  }
})

// Adicionar ao carrinho (delegação)
qs(SELECTORS.productGrid).addEventListener('click', (e) => {
  const btn = e.target.closest('.add-to-cart')
  if (!btn) return

  const productId = Number(btn.dataset.productId)
  const product = products.find((p) => p.id === productId)
  if (!product) return

  cart.push(product)
  updateCartCount()
  announce(`${product.name} adicionado ao carrinho`)
  showToast(`${product.name} adicionado ao carrinho!`)
})

// Remover do carrinho (delegação)
qs(SELECTORS.cartItems).addEventListener('click', (e) => {
  const btn = e.target.closest('.remove-from-cart')
  if (!btn) return

  const productId = Number(btn.dataset.productId)
  const index = cart.findIndex((item) => item.id === productId)
  if (index === -1) return

  const removed = cart.splice(index, 1)[0]
  updateCartCount()
  renderCartItems()
  announce(`${removed.name} removido do carrinho`)
  showToast(`${removed.name} removido do carrinho!`, 'info')
})

// Keyboard support para add-to-cart
qs(SELECTORS.productGrid).addEventListener('keydown', (e) => {
  if (e.key !== KEYS.ENTER && e.key !== KEYS.SPACE) return
  const btn = e.target.closest('.add-to-cart')
  if (!btn) return
  e.preventDefault()
  btn.click()
})

/* ============================================
   INICIALIZAÇÃO
   ============================================ */
renderProducts(filteredProducts)
updateCartCount()

// Garante que o carrinho comece fechado
qs(SELECTORS.cartDrawer).setAttribute('inert', '')
```

---

## 4. Web Component Acessível (Shadow DOM + delegatesFocus)

```javascript
// components/product-card.js

const template = document.createElement('template')
template.innerHTML = `
  <style>
    :host {
      display: block;
      border: 1px solid var(--color-border, #ccc);
      border-radius: 8px;
      padding: 16px;
      font-family: system-ui, sans-serif;
    }

    :host(:focus-within) {
      outline: 2px solid var(--color-focus, #0055cc);
      outline-offset: 2px;
    }

    h3 {
      margin: 0 0 8px;
      font-size: 1.125rem;
    }

    .price {
      font-weight: 700;
      color: var(--color-primary, #0055cc);
      margin: 8px 0;
    }

    button {
      min-height: 44px;
      min-width: 44px;
      padding: 8px 16px;
      cursor: pointer;
      border: 1px solid var(--color-primary, #0055cc);
      background: var(--color-primary, #0055cc);
      color: white;
      font-size: 1rem;
      border-radius: 4px;
    }

    button:hover {
      opacity: 0.9;
    }

    @media (forced-colors: active) {
      :host {
        border: 1px solid ButtonText;
        background: Canvas;
        color: CanvasText;
      }
      button {
        border: 1px solid ButtonText;
        background: ButtonFace;
        color: ButtonText;
      }
    }
  </style>
  <h3><slot name="name"></slot></h3>
  <p class="price"><slot name="price"></slot></p>
  <button part="add-button"><slot name="action">Adicionar</slot></button>
`

class ProductCard extends HTMLElement {
  constructor() {
    super()
    this.attachShadow({ mode: 'open', delegatesFocus: true })
    this.shadowRoot.append(template.content.cloneNode(true))
  }

  static get observedAttributes() {
    return ['aria-label', 'disabled']
  }

  attributeChangedCallback(name, oldVal, newVal) {
    if (name === 'disabled') {
      const btn = this.shadowRoot.querySelector('button')
      btn.disabled = newVal !== null
      btn.setAttribute('aria-disabled', newVal !== null)
    }
  }

  get disabled() {
    return this.hasAttribute('disabled')
  }

  set disabled(val) {
    if (val) this.setAttribute('disabled', '')
    else this.removeAttribute('disabled')
  }
}

customElements.define('product-card', ProductCard)
```

Uso no HTML:

```html
<product-card aria-label="Notebook Pro — R$ 4.999">
  <span slot="name">Notebook Pro</span>
  <span slot="price">R$ 4.999,00</span>
  <span slot="action">Comprar</span>
</product-card>
```

---

