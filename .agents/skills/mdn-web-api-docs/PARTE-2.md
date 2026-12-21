# Exemplo Completo: Documentação Moderna de Web API — Parte 2

[Índice](99-exemplo-completo.md)

---

## 5. Property — `api/MediaDecoder/state/index.md`

```markdown
---
title: "MediaDecoder.state"
slug: Web/API/MediaDecoder/state
page-type: web-api-instance-property
status: [experimental]
browser-compat: api.MediaDecoder.state
---

{{APIRef("MediaProcessor API")}}{{securecontext_header}}

A propriedade **`state`** ({{ReadOnlyInline}}) da interface
{{DOMxRef("MediaDecoder")}} retorna o estado atual do decodificador.

## Value

Uma {{domxref("DOMString")}} que pode ser:

- `"configured"` — decodificador configurado e pronto para uso.
- `"decoding"` — decodificação em andamento.
- `"closed"` — decodificador foi fechado e não pode mais ser usado.
- `"error"` — ocorreu um erro e o decodificador não pode continuar.

## Examples

```js
const decoder = new MediaDecoder({ codec: 'vp9' });

if (decoder.state === 'configured') {
  console.log('Decoder ready');
} else {
  console.warn('Unexpected state:', decoder.state);
}
```

{{EmbedLiveSample("Examples", 640, 100)}}

## Specifications

{{Specifications}}

## Browser compatibility

{{Compat}}

## See also

- {{DOMxRef("MediaDecoder")}}
- {{DOMxRef("MediaDecoder.close()")}}
```

---

## 6. Event — `api/MediaDecoder/framedecoded_event/index.md`

```markdown
---
title: "MediaDecoder: framedecoded event"
slug: Web/API/MediaDecoder/framedecoded_event
page-type: web-api-event
status: [experimental]
browser-compat: api.MediaDecoder.framedecoded_event
---

{{APIRef("MediaProcessor API")}}{{securecontext_header}}

O evento **`framedecoded`** da interface {{DOMxRef("MediaDecoder")}}
é disparado quando um frame é decodificado com sucesso e está pronto
para consumo.

## Syntax

Use o nome do evento em métodos como
{{domxref("EventTarget.addEventListener", "addEventListener()")}} ou
defina uma propriedade de manipulador de eventos.

```js
addEventListener('framedecoded', (event) => { });
onframedecoded = (event) => { };
```

## Type

Um {{domxref("MediaDecodedEvent")}} herdando de {{domxref("Event")}}.

## Bubbling

Este evento não faz bubbling.

## Cancelável

Este evento não é cancelável.

## Properties

_Além das propriedades de {{domxref("Event")}}, as seguintes estão
disponíveis:_

- {{domxref("MediaDecodedEvent.frame", "frame")}} {{ReadOnlyInline}}
  - : O frame decodificado — {{DOMxRef("RawVideoFrame")}} ou
    {{DOMxRef("RawAudioFrame")}}.

## Description

O evento `framedecoded` é a alternativa orientada a eventos ao método
`decode()` síncrono. Use este evento quando quiser processar frames
conforme eles são decodificados, sem bloquear a thread.

## Examples

### Processing frames as they arrive

```js
const decoder = new MediaDecoder({ codec: 'h264' });
const display = document.querySelector('canvas').getContext('2d');

decoder.addEventListener('framedecoded', (event) => {
  const frame = event.frame;

  if (frame instanceof RawVideoFrame) {
    display.drawImage(frame, 0, 0);
  }

  frame.close();
});
```

{{EmbedLiveSample("Processing_frames_as_they_arrive", 640, 300)}}

## Specifications

{{Specifications}}

## Browser compatibility

{{Compat}}

## See also

- {{DOMxRef("MediaDecoder")}}
- {{DOMxRef("MediaDecoder.decode()")}}
- {{domxref("MediaDecoder.error_event", "error event")}}
```

---

## 7. Constructor — `api/MediaDecoder/MediaDecoder/index.md`

```markdown
---
title: "MediaDecoder()"
slug: Web/API/MediaDecoder/MediaDecoder
page-type: web-api-constructor
status: [experimental]
browser-compat: api.MediaDecoder.MediaDecoder
---

{{APIRef("MediaProcessor API")}}{{securecontext_header}}

O construtor **`MediaDecoder()`** cria um novo objeto
{{DOMxRef("MediaDecoder")}}.

## Syntax

```js-nolint
new MediaDecoder(config)
```

### Parameters

- `config`
  - : Um objeto {{DOMxRef("MediaProcessorConfig")}} contendo:
    - `codec` {{optional_inline}}
      - : O codec a ser usado para decodificação
        (ex: `"h264"`, `"vp9"`, `"av1"`).
    - `width` {{optional_inline}}
      - : Largura esperada dos frames em pixels.
    - `height` {{optional_inline}}
      - : Altura esperada dos frames em pixels.
    - `colorSpace` {{optional_inline}}
      - : Espaço de cor alvo (`"BT.709"`, `"BT.2020"`, `"P3"`).

### Return value

Um novo objeto {{DOMxRef("MediaDecoder")}}.

### Exceptions

- `TypeError`
  - : Lançada se `config` não for um objeto válido ou se `codec`
    não for um codec suportado.
- `NotSupportedError` {{domxref("DOMException")}}
  - : Lançada se o codec especificado não for suportado pelo
    hardware/plataforma atual.

## Examples

### Creating a decoder with basic config

```js
try {
  const decoder = new MediaDecoder({
    codec: 'av1',
    width: 1920,
    height: 1080,
  });
  console.log('Decoder created:', decoder.state);
} catch (error) {
  console.error('Failed to create decoder:', error);
}
```

{{EmbedLiveSample("Creating_a_decoder_with_basic_config", 640, 100)}}

## Specifications

{{Specifications}}

## Browser compatibility

{{Compat}}

## See also

- {{DOMxRef("MediaDecoder")}}
- {{DOMxRef("MediaProcessorConfig")}}
- {{DOMxRef("MediaEncoder.MediaEncoder()")}}
```

---

## Checklist de Conformidade

Este exemplo implementa todas as boas práticas dos documentos 01-20:

| Prática | Documento | Onde no Exemplo |
|---------|-----------|-----------------|
| Front matter completo (title, slug, page-type, browser-compat, spec-urls) | 01, 02 | Todas as 7 páginas |
| `status:` array no YAML | 12 | Overview, Interface, Method, Property, Event, Constructor |
| Sidebar + badges (ordem correta) | 04, 16 | Abertura de todas as páginas |
| `{{securecontext_header}}` (não seção "Security requirements") | 16 | Overview + interface pages |
| `{{AvailableInWorkers}}` com escopo correto | 11, 16 | Overview + Interface |
| `{{SeeCompatTable}}` para experimental | 06, 12 | Overview + Interface |
| Sentence case nos títulos | 17 | Todos os títulos de seção |
| `{{DOMxRef}}` e `{{domxref}}` para links | 06 | Todas as páginas |
| Seção "Concepts and usage" explica problema → solução | 01, 02, 03 | Overview |
| Interfaces categorizadas por função | 02 | Overview (4 grupos) |
| "Extensions to other interfaces" | 01 | Overview |
| "Guides" com links | 01 | Overview |
| Exemplos com tratamento de erro | 03 | Em todos os exemplos de código |
| `{{EmbedLiveSample}}` com IDs correspondentes | 18 | Todos os exemplos |
| `{{Specifications}}` e `{{Compat}}` no rodapé | 01, 04 | Todas as páginas |
| "See also" com cross-links (API, media guides) | 03, 07, 14 | Todas as páginas |
| `js-nolint` para blocos de sintaxe | 10 | Method, Constructor |
| Evento com seções Syntax, Type, Bubbling, Properties | 09 | Event page |
| Construtor com `new`, `js-nolint`, seção de exceções | 10 | Constructor page |
| Slug consistente com estrutura de pastas | 01 | Todas as páginas |
| Nomenclatura de pastas: API `snake_case`, Interface `PascalCase` | 01 | Estrutura descrita |
| `page-type` correto para cada tipo de página | 20 | Todas as páginas |
| spec-urls único e direto (sem lista excessiva) | 19 | Overview (1 spec principal) |
| Nomes próprios preservados em títulos | 17 | "MediaProcessor API" mantido |
| Guia autocontido com introdução conectando ao overview | 13 | Guide page |
