# Exemplo Moderno de Implementação Acessível — Parte 3

[Índice](EXEMPLO-MODERNO.md)

---

## 5. Formulário com Validação Acessível

```javascript
// Validation patterns reutilizáveis
const VALIDATORS = {
  email: (v) => /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(v),
  required: (v) => v.trim().length > 0,
  minLength: (min) => (v) => v.trim().length >= min,
  pattern: (re) => (v) => re.test(v),
}

function validateField(input) {
  const field = input.closest('.field') || input
  const errorEl = field.querySelector('.error-message')
    || field.querySelector(`[id="${input.getAttribute('aria-errormessage')}"]`)
    || document.getElementById(input.getAttribute('aria-errormessage'))

  let valid = true
  let message = ''

  if (input.required && !VALIDATORS.required(input.value)) {
    valid = false
    message = 'Este campo é obrigatório.'
  } else if (input.type === 'email' && input.value && !VALIDATORS.email(input.value)) {
    valid = false
    message = 'Informe um e-mail válido.'
  }

  input.setAttribute('aria-invalid', String(!valid))
  if (errorEl) {
    errorEl.textContent = message
    errorEl.hidden = valid
  }

  return valid
}

function validateForm(form) {
  const inputs = qsa('input[required], input[type="email"], [aria-invalid]', form)
  let firstInvalid = null
  let isValid = true

  for (const input of inputs) {
    if (!validateField(input)) {
      isValid = false
      if (!firstInvalid) firstInvalid = input
    }
  }

  if (!isValid) {
    // Foca no primeiro erro
    firstInvalid.focus()

    // Anuncia resumo de erros
    const summary = form.querySelector('[role="alert"]')
    if (summary) {
      summary.focus()
      announce('Erros encontrados no formulário. Corrija os campos destacados.')
    }
  }

  return isValid
}

// Validação em tempo real
document.addEventListener('blur', (e) => {
  const input = e.target.closest('input, select, textarea')
  if (input && input.form && input.form.id === 'filter-form') {
    validateField(input)
  }
}, true)
```

---

## 6. Testes de Acessibilidade (CI + Unitários)

```javascript
// product-card.test.js — Teste com jest-axe
import { render } from '@testing-library/react'
import { axe, toHaveNoViolations } from 'jest-axe'

expect.extend(toHaveNoViolations)

test('ProductCard não tem violações de a11y', async () => {
  const { container } = render(
    `<product-card aria-label="Mouse — R$ 199">
      <span slot="name">Mouse</span>
      <span slot="price">R$ 199,00</span>
    </product-card>`
  )
  const results = await axe(container)
  expect(results).toHaveNoViolations()
})
```

```javascript
// cypress/e2e/a11y.cy.js — Teste E2E
describe('Acessibilidade da Loja', () => {
  beforeEach(() => {
    cy.visit('/')
    cy.injectAxe()
  })

  it('Homepage sem violações críticas', () => {
    cy.checkA11y(null, { includedImpacts: ['critical'] })
  })

  it('Skip link leva ao main', () => {
    cy.get('a.skip-link').focus()
    cy.realPress('Enter')
    cy.focused().should('have.id', 'main-content')
  })

  it('Carrinho gerencia foco corretamente', () => {
    cy.get('#cart-toggle').click()
    cy.focused().should('be.within', '#cart-drawer')
    cy.realPress('Escape')
    cy.focused().should('have.id', 'cart-toggle')
  })

  it('Filtro anuncia resultados', () => {
    cy.get('#filter-form button[type="submit"]').click()
    cy.get('#product-grid').should('contain', '6 produtos encontrados')
  })

  it('Teclado navega pelos produtos', () => {
    cy.get('.add-to-cart').first().focus()
    cy.realPress('Enter')
    cy.get('.cart-count').should('contain', '1')
  })
})
```

---

## 7. Pipeline CI de Acessibilidade

```yaml
# .github/workflows/a11y.yml
name: Acessibilidade
on: [pull_request]

jobs:
  a11y:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
      - run: npm ci

      - name: Lint a11y
        run: npx eslint --plugin jsx-a11y src/

      - name: Testes unitários com axe
        run: npx jest --coverage --testMatch "**/*.a11y.test.js"

      - name: Build
        run: npm run build

      - name: Start server
        run: npm run start & npx wait-on http://localhost:3000

      - name: Lighthouse CI
        run: npx lhci autorun
        env:
          LHCI_GITHUB_TOKEN: ${{ secrets.LHCI_GITHUB_TOKEN }}

      - name: Pa11y CI
        run: npx pa11y-ci

      - name: Cypress a11y
        run: npx cypress run --spec "cypress/e2e/a11y/**"
```

---

## 8. Checklist Integrado (Todas as Boas Práticas)

### HTML Semântico
- [ ] `<main>` único por página
- [ ] `<nav>`, `<header>`, `<footer>`, `<aside>`, `<section>` com labels
- [ ] Headings hierárquicos (`h1`→`h2`→`h3`)
- [ ] Skip link presente e funcional
- [ ] `lang="pt-BR"` no `<html>`
- [ ] `<title>` descritivo por página

### ARIA
- [ ] `aria-label`/`aria-labelledby` em landmarks sem heading
- [ ] `aria-expanded` + `aria-controls` em toggles
- [ ] `aria-modal="true"` + `inert` em dialogs
- [ ] `aria-live="polite"` em regiões dinâmicas
- [ ] `aria-atomic="true"` quando contexto completo é necessário
- [ ] `aria-invalid` + `aria-errormessage` em campos com erro
- [ ] `role="list"` + `role="listitem"` quando `display` quebra semântica

### Teclado
- [ ] Todos os widgets operáveis por teclado
- [ ] Roving tabindex em widgets compostos
- [ ] Focus trap em modais
- [ ] Foco retorna ao elemento de origem ao fechar
- [ ] `tabindex` positivo nunca usado
- [ ] `:focus-visible` visível em todos os elementos

### Cor e Contraste
- [ ] Texto normal ≥ 4.5:1
- [ ] Texto grande ≥ 3:1
- [ ] UI components ≥ 3:1
- [ ] Informação não transmitida só por cor
- [ ] Modo escuro testado
- [ ] `prefers-contrast: more` implementado
- [ ] `forced-colors: active` testado (WHCM)

### Preferências do SO
- [ ] `prefers-reduced-motion: reduce`
- [ ] `prefers-reduced-transparency: reduce`
- [ ] `prefers-color-scheme: dark`
- [ ] `prefers-contrast: more`

### Formulários
- [ ] Todo input tem `<label>` explícito
- [ ] `fieldset` + `legend` para grupos
- [ ] `aria-describedby` para instruções
- [ ] `autocomplete` em campos comuns
- [ ] Mensagens de erro com `role="alert"`
- [ ] Validação em tempo real com `aria-invalid`

### Multimedia
- [ ] `alt` descritivo em imagens informativas
- [ ] `alt=""` em imagens decorativas
- [ ] SVG inline: `role="img"` + `<title>` ou `aria-label`
- [ ] SVG decorativo: `aria-hidden="true"` + `focusable="false"`
- [ ] Canvas com fallback textual e `aria-label`

### Web Components
- [ ] `delegatesFocus: true` em interactive widgets
- [ ] Atributos ARIA encaminhados do host para o shadow
- [ ] Slots preservam semântica do conteúdo projetado
- [ ] `part` exportado para estilização externa

### Testes
- [ ] eslint-plugin-jsx-a11y no pipeline
- [ ] jest-axe em componentes
- [ ] cypress-axe nos fluxos críticos
- [ ] Lighthouse CI com score ≥ 90
- [ ] Pa11y CI com WCAG2AA
- [ ] Teste manual com NVDA + Chrome
- [ ] Teste manual com VoiceOver + Safari
- [ ] Teste manual com TalkBack + Android
- [ ] Teste com zoom 400%
- [ ] Teste apenas com teclado
- [ ] Teste com WHCM ativo
- [ ] Teste com `prefers-reduced-motion: reduce`

---

## 9. Referências

| Recurso | Link |
|---------|------|
| WCAG 2.2 Specification | https://www.w3.org/TR/WCAG22/ |
| WAI-ARIA Authoring Practices | https://www.w3.org/WAI/ARIA/apg/ |
| ARIA Spec | https://www.w3.org/TR/wai-aria-1.2/ |
| axe-core | https://github.com/dequelabs/axe-core |
| Radix UI (componentes acessíveis) | https://www.radix-ui.com/ |
| Headless UI | https://headlessui.com/ |
| MDN Accessibility | https://developer.mozilla.org/en-US/docs/Web/Accessibility |
| WebAIM Contrast Checker | https://webaim.org/resources/contrastchecker/ |
| WICG inert polyfill | https://github.com/WICG/inert |
