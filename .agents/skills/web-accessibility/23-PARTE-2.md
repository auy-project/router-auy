# Testes Avançados de Acessibilidade — Parte 2

[Índice](23-advanced-testing.md)

---

## Acessibilidade em Storybook

### Configuração do addon a11y

```javascript
// .storybook/main.js
module.exports = {
  addons: ['@storybook/addon-a11y'],
};
```

### Stories com testes automáticos

```javascript
// Button.stories.js
import { within, userEvent } from '@storybook/testing-library';

export default {
  title: 'Components/Button',
  component: Button,
  parameters: {
    a11y: {
      config: {
        rules: [
          { id: 'color-contrast', enabled: false },
        ],
      },
    },
  },
};

export const Primary = {
  args: {
    variant: 'primary',
    children: 'Clique aqui',
  },
};

export const Disabled = {
  args: {
    disabled: true,
    children: 'Desabilitado',
  },
  parameters: {
    a11y: {
      config: {
        rules: [{ id: 'button-name', enabled: true }],
      },
    },
  },
};
```

### Play Function + axe

```javascript
export const ComErro = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByText('Enviar'));
    // axe roda automaticamente via addon
  },
};
```

---

## Testes de Leitor de Tela Automatizados

### NVDA + speechLogger

```python
# script python para testar anúncios NVDA
import subprocess
import time

# Iniciar NVDA com speech logger
nvda = subprocess.Popen([
    'nvda.exe', '-c', 'test-config.ini',
    '--log-file=nvda-speech.log'
])

# Navegar no navegador
subprocess.run([
    'chrome.exe', '--new-window', 'http://localhost:3000'
])

# Interagir e capturar fala
time.sleep(2)
with open('nvda-speech.log', 'r') as f:
    anuncios = f.read()

assert 'Banner' in anuncios
assert 'Navegação principal' in anuncios
```

### VoiceOver + macOS Accessibility API

```bash
# macOS: usar osascript para controlar VoiceOver
osascript -e '
tell application "System Events"
    keystroke "F5" using command down  -- ativar VoiceOver
    delay 2
    keystroke tab  -- navegar
    delay 1
    -- capturar anúncio
end tell
'
```

---

## Cobertura de Testes por Critério WCAG

| Critério | Teste Automatizado | Teste Manual |
|----------|-------------------|--------------|
| 1.1.1 Non-text Content | axe, Pa11y | Verificar alt text |
| 1.3.1 Info and Relationships | axe | NVDA headings/landmarks |
| 1.4.1 Use of Color | axe (parcial) | Inspeção visual |
| 1.4.3 Contrast Minimum | axe, Lighthouse | WebAIM Contrast Checker |
| 2.1.1 Keyboard | axe | Navegação completa por Tab |
| 2.4.1 Bypass Blocks | axe (parcial) | Verificar skip link |
| 2.4.4 Link Purpose | axe (parcial) | Ler links fora de contexto |
| 2.4.7 Focus Visible | axe | Tab + verificar focus ring |
| 3.3.2 Labels/Instructions | axe, Lighthouse | VoiceOver |
| 4.1.2 Name Role Value | axe | NVDA + elementos custom |

---

## Pipeline CI Completo

```yaml
# .github/workflows/a11y-full.yml
name: Acessibilidade Completa
on:
  pull_request:
    branches: [main]

jobs:
  lint:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: npm ci
      - run: npx eslint --plugin jsx-a11y src/

  unit-test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: npm ci
      - run: npx jest --coverage

  e2e-a11y:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: npm ci
      - run: npm run build
      - name: Start server
        run: npm run start & npx wait-on http://localhost:3000
      - name: Cypress a11y tests
        run: npx cypress run --spec "cypress/e2e/a11y/**"
      - name: Pa11y CI
        run: npx pa11y-ci

  lighthouse:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: npm ci
      - run: npm run build
      - name: Lighthouse CI
        run: npx lhci autorun
```

---

## Checklist de Ferramentas

| Ferramenta | Uso | Integração |
|-----------|-----|------------|
| eslint-plugin-jsx-a11y | Lint em tempo de dev | ESLint |
| axe-core | Teste unitário de componentes | Jest, Mocha |
| @axe-core/react | Console warnings em dev | React |
| cypress-axe | Teste E2E de acessibilidade | Cypress |
| @axe-core/playwright | Teste de página completa | Playwright |
| Lighthouse CI | Auditoria em CI | GitHub Actions |
| Pa11y CI | Auditoria com múltiplos runners | CI/CD |
| Storybook addon-a11y | Teste visual de componentes | Storybook |
| WAVE | Auditoria manual | Extensão browser |
| Accessibility Insights | Teste manual + automated | Extensão browser |
| NVDA + JAWS | Teste com leitor de tela | Desktop |
| VoiceOver | Teste iOS/macOS | Nativo |
| TalkBack | Teste Android | Nativo |
| WebAIM Contrast Checker | Verificação de contraste | Online |

---

## Checklist Final
- [ ] eslint-plugin-jsx-a11y configurado e sem warnings
- [ ] Testes unitários com jest-axe em todos os componentes
- [ ] @axe-core/react rodando em ambiente de desenvolvimento
- [ ] Cypress + cypress-axe nos fluxos críticos
- [ ] Playwright + @axe-core/playwright nas páginas principais
- [ ] Lighthouse CI com threshold mínimo de 90% acessibilidade
- [ ] Pa11y CI com standard WCAG2AA
- [ ] Storybook com addon-a11y ativo
- [ ] Pipeline CI completo (lint → unit → e2e → lighthouse)
- [ ] Teste manual com NVDA + Chrome em fluxos críticos
- [ ] Teste manual com VoiceOver + Safari
- [ ] Teste manual com TalkBack + Android
- [ ] Teste com zoom 200% e 400%
- [ ] Teste com navegação apenas por teclado
- [ ] Teste com Windows High Contrast Mode
- [ ] Teste com prefers-reduced-motion ativo
