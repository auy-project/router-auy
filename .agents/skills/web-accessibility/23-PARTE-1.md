# Testes Avançados de Acessibilidade — Parte 1

[Índice](23-advanced-testing.md)

---

## Estratégia de Testes

```
Testes Automatizados (40-50% dos problemas)
├── Unitários (eslint-plugin-jsx-a11y)
├── Componentes (axe-core integrado)
├── Integração (Cypress + cypress-axe, Playwright)
├── E2E (Lighthouse CI, Pa11y CI)
└── Build-time (axe-core + CLI)

Testes Manuais (30-40%)
├── Navegação por teclado
├── Leitores de tela (NVDA, VoiceOver, TalkBack)
├── Configurações do SO (WHCM, reduce motion)
└── Zoom e redimensionamento

Testes com Usuários Reais (10-20%)
├── Pessoas com deficiências diversas
└── Testes de usabilidade com AT
```

---

## axe-core em Testes Unitários (React)

### Configuração com jest-axe

```javascript
// npm install --save-dev jest-axe @testing-library/react

import { render } from '@testing-library/react';
import { axe, toHaveNoViolations } from 'jest-axe';

expect.extend(toHaveNoViolations);

test('Botão não tem violações de a11y', async () => {
  const { container } = render(<button>Clique aqui</button>);
  const results = await axe(container);
  expect(results).toHaveNoViolations();
});

test('Modal tem foco gerenciado', async () => {
  const { container } = render(<Modal aberto={true} />);
  const results = await axe(container);
  expect(results).toHaveNoViolations();
});
```

### Configuração com regras customizadas

```javascript
test('Verificar regras específicas', async () => {
  const { container } = render(<Componente />);
  const results = await axe(container, {
    rules: {
      'color-contrast': { enabled: true },
      'aria-allowed-attr': { enabled: true },
    },
    runOnly: {
      type: 'tag',
      values: ['wcag2a', 'wcag2aa'],
    },
  });
  expect(results).toHaveNoViolations();
});
```

---

## @axe-core/react em Tempo de Desenvolvimento

```javascript
// index.js ou App.jsx
if (process.env.NODE_ENV !== 'production') {
  const axe = require('@axe-core/react');
  axe(React, ReactDOM, 1000, {
    disableDeduplicate: true,
    // Opções adicionais
  });
}
```

Isso loga violações de acessibilidade diretamente no console do navegador durante o desenvolvimento.

---

## Cypress + cypress-axe

### Instalação

```bash
npm install --save-dev cypress cypress-axe
```

### Comando customizado (support/commands.js)

```javascript
import 'cypress-axe';

Cypress.Commands.add('checkA11y', (context = null, options = {}) => {
  cy.injectAxe();
  cy.checkA11y(context, {
    runOnly: ['wcag2a', 'wcag2aa'],
    includedImpacts: ['critical', 'serious'],
    ...options,
  }, (violations) => {
    cy.task('log', `⛔ ${violations.length} violações encontradas`);
    violations.forEach(v => {
      cy.task('log', `  ${v.id} - ${v.description}`);
    });
  });
});
```

### Teste

```javascript
describe('Página de login - Acessibilidade', () => {
  beforeEach(() => {
    cy.visit('/login');
    cy.injectAxe();
  });

  it('Não tem violações críticas', () => {
    cy.checkA11y(null, { includedImpacts: ['critical'] });
  });

  it('Formulário tem labels corretos', () => {
    cy.checkA11y('form', {
      rules: {
        'label': { enabled: true },
        'label-title-only': { enabled: false },
      },
    });
  });

  it('Mensagem de erro é acessível', () => {
    cy.get('button[type="submit"]').click();
    cy.get('[role="alert"]').should('exist');
    cy.checkA11y();
  });
});
```

---

## Playwright + axe-core

### Configuração

```bash
npm install --save-dev @playwright/test axe-core
```

### Teste com Playwright

```javascript
// tests/a11y.spec.js
const { test, expect } = require('@playwright/test');
const AxeBuilder = require('@axe-core/playwright').default;

test('Homepage sem violações de acessibilidade', async ({ page }) => {
  await page.goto('https://exemplo.com');
  await page.waitForLoadState('networkidle');

  const results = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa'])
    .disableRules(['color-contrast']) // regra específica
    .analyze();

  expect(results.violations).toEqual([]);
});

test('Modal tem foco correto', async ({ page }) => {
  await page.goto('/dashboard');
  await page.click('#abrir-modal');

  results = await new AxeBuilder({ page })
    .include('#modal-principal')
    .analyze();

  expect(results.violations.length).toBe(0);
});
```

### Snapshot de Acessibilidade

```javascript
const { test, expect } = require('@playwright/test');

test('Accessibility snapshot comparison', async ({ page }) => {
  await page.goto('/relatorio');
  const snapshot = await page.accessibility.snapshot();
  expect(snapshot).toMatchSnapshot('relatorio-a11y.json');
});
```

---

## Lighthouse CI

### Configuração (lighthouserc.js)

```javascript
module.exports = {
  ci: {
    collect: {
      url: [
        'http://localhost:3000/',
        'http://localhost:3000/produtos',
        'http://localhost:3000/contato',
      ],
      numberOfRuns: 3,
      settings: {
        onlyCategories: ['accessibility'],
      },
    },
    assert: {
      assertions: {
        'categories:accessibility': ['error', { minScore: 0.9 }],
        'color-contrast': ['error', { minScore: 1 }],
        'aria-allowed-attr': ['error'],
        'label': ['error'],
      },
    },
    upload: {
      target: 'temporary-public-storage',
    },
  },
};
```

### Comando

```bash
npx lhci autorun
```

### GitHub Action

```yaml
# .github/workflows/lighthouse.yml
name: Lighthouse CI
on: [push]
jobs:
  lhci:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
      - run: npm install
      - run: npm run build
      - name: Start server
        run: npm run start & npx wait-on http://localhost:3000
      - name: Lighthouse CI
        run: npx lhci autorun
```

---

## Pa11y CI

### Configuração (.pa11yci)

```json
{
  "defaults": {
    "timeout": 30000,
    "standard": "WCAG2AA",
    "runners": ["axe", "htmlcs"],
    "threshold": 0,
    "ignore": [
      "color-contrast"
    ],
    "viewport": {
      "width": 1280,
      "height": 1024
    }
  },
  "urls": [
    "http://localhost:3000/",
    "http://localhost:3000/login",
    "http://localhost:3000/dashboard"
  ]
}
```

### Comando

```bash
npx pa11y-ci
```

### GitHub Action

```yaml
# .github/workflows/pa11y.yml
name: Pa11y CI
on: [pull_request]
jobs:
  a11y:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: actions/setup-node@v4
      - run: npm install
      - run: npm run build
      - name: Start server
        run: npm run start & npx wait-on http://localhost:3000
      - name: Run Pa11y
        run: npx pa11y-ci --config .pa11yci
```

---

## Testes de Regressão Visual com Acessibilidade

```bash
npm install --save-dev @percy/cli percy-cypress
```

```javascript
// Cypress + Percy para captura visual + a11y
cy.visit('/');
cy.injectAxe();
cy.checkA11y();
cy.percySnapshot(); // captura visual para regressão
```

---

