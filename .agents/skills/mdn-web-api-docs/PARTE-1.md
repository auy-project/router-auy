# Exemplo Completo: Documentação Moderna de Web API — Parte 1

[Índice](99-exemplo-completo.md)

---

## 1. API Overview — `api/media_processor_api/index.md`

```markdown
---
title: MediaProcessor API
slug: Web/API/MediaProcessor_API
page-type: web-api-overview
status: [experimental]
browser-compat: api.MediaProcessor
spec-urls: https://mediaprocessor.spec.whatwg.org/
---

{{DefaultAPISidebar("MediaProcessor API")}}{{securecontext_header}}{{AvailableInWorkers("window_and_dedicated")}}{{SeeCompatTable}}

A **MediaProcessor API** fornece um pipeline de baixa latência para
codificar, decodificar e transformar fluxos de áudio e vídeo diretamente
em JavaScript, sem depender de elementos de mídia do HTML. Ela resolve
o problema de processamento de mídia em tempo real em aplicações como
edição de vídeo no navegador, streaming adaptativo e análise de mídia.

## Concepts and usage

Aplicações web tradicionais dependem de `<video>` e `<audio>` para
reprodução, mas essas abstrações não expõem os frames individuais
codificados ou decodificados. A MediaProcessor API preenche essa lacuna:

1. **Acesso a frames brutos**: decodifique para `RawVideoFrame` e
   `RawAudioFrame` para processamento pixel-a-pixel ou sample-a-sample.
2. **Codificação seletiva**: codifique frames processados de volta para
   o formato desejado (H.264, AAC, Opus).
3. **Pipeline conectável**: encadeie transformações usando
   `MediaProcessorTransform` baseado em `TransformStream`.

### Fluxo básico

```
Source (camera, file, network)
  → MediaDecoder (encoded → raw)
    → MediaProcessorTransform (raw → processed raw)
      → MediaEncoder (raw → encoded)
        → Destination (file, network, display)
```

### Diferenciais

- **Sem dependência de DOM**: funciona em Workers (thread separada).
- **Controle granular**: defina bitrate, codec, resolução por frame.
- **Baixa latência**: pipeline em memória sem roundtrips à GPU (salvo
  renderização final).

## Interfaces

### Codificação e decodificação

- {{DOMxRef("MediaDecoder")}} — decodifica fluxos encoded para frames raw.
- {{DOMxRef("MediaEncoder")}} — codifica frames raw para fluxos encoded.

### Manipulação de frames

- {{DOMxRef("RawVideoFrame")}} — representa um frame de vídeo decodificado
  (RGBA, YUV, etc.).
- {{DOMxRef("RawAudioFrame")}} — representa um buffer de áudio decodificado
  (Float32, Int16, etc.).

### Pipeline e transformação

- {{DOMxRef("MediaProcessorTransform")}} — transformação personalizada
  operando sobre frames raw.
- {{DOMxRef("MediaProcessorPipeline")}} — gerencia o grafo completo de
  decodificadores, transformações e codificadores.

### Suporte e configuração

- {{DOMxRef("MediaCapabilities")}} — consulta codecs, resoluções e perfis
  suportados.
- {{DOMxRef("MediaProcessorConfig")}} — dicionário de configuração para
  codificadores e decodificadores.

## Extensions to other interfaces

_Esta API estende as seguintes interfaces:_

- {{DOMxRef("Window")}} e {{DOMxRef("DedicatedWorkerGlobalScope")}}:
  - {{domxref("Window/createMediaProcessor", "createMediaProcessor()")}} —
    ponto de entrada para o pipeline.
- {{DOMxRef("ReadableStream")}}:
  - {{domxref("ReadableStream/pipeThrough", "pipeThrough(MediaProcessorTransform)")}} —
    integração direta com Streams API.

## Security requirements

{{securecontext_header}}

A MediaProcessor API requer contexto seguro (HTTPS ou localhost).
Além disso:

- A política `Permissions-Policy` pode restringir acesso a codecs
  específicos via diretiva `media-processing`.
- Em Workers, o escopo deve ser `DedicatedWorkerGlobalScope` — service
  e shared workers não são suportados.

## Examples

### Basic decode and render

```html
<video id="source" src="input.webm" controls></video>
<canvas id="output" width="640" height="480"></canvas>
```

```js
const decoder = new MediaDecoder({
  codec: 'vp8',
  width: 640,
  height: 480,
});

const canvas = document.getElementById('output');
const ctx = canvas.getContext('2d');

decoder.addEventListener('framedecoded', (event) => {
  const frame = event.frame;
  ctx.drawImage(frame, 0, 0);
  frame.close();
});

const source = document.getElementById('source');
const stream = source.captureStream();
const reader = stream.getVideoTracks()[0].getProcessor();

for await (const chunk of reader.readable) {
  decoder.decode(chunk);
}
```

{{EmbedLiveSample("Basic_decode_and_render", 640, 520)}}

### Encoding with custom bitrate

```js
try {
  const encoder = new MediaEncoder({
    codec: 'h264',
    bitrate: 2_000_000, // 2 Mbps
    framerate: 30,
  });

  const config = await MediaCapabilities.encodingInfo({
    codec: 'h264',
    bitrate: 2_000_000,
  });

  if (!config.supported) {
    console.warn('H.264 not supported, falling back to VP9');
    encoder.codec = 'vp9';
  }

  const rawFrame = new RawVideoFrame(
    new Uint8Array(width * height * 4),
    { width, height, format: 'RGBA' }
  );

  const encoded = encoder.encode(rawFrame);
  console.log('Encoded chunk:', encoded.byteLength, 'bytes');
  rawFrame.close();
} catch (error) {
  console.error('Encoding failed:', error);
}
```

{{EmbedLiveSample("Encoding_with_custom_bitrate", 640, 300)}}

## Specifications

{{Specifications}}

## Browser compatibility

{{Compat}}

## See also

- [Using the MediaProcessor API](/en-US/docs/Web/API/MediaProcessor_API/Using_MediaProcessor)
- [WebCodecs API](/en-US/docs/Web/API/WebCodecs_API) — API predecessor
  com conceitos similares
- [Streams API](/en-US/docs/Web/API/Streams_API) — base do pipeline
- [Canvas API](/en-US/docs/Web/API/Canvas_API) — renderização de frames
- [Media Capture and Streams](/en-US/docs/Web/API/Media_Capture_and_Streams_API)
  — captura de fontes de mídia
- [Media guides](/en-US/docs/Web/Media/Guides) — guias transversais de
  codecs, containers e delivery
```

---

## 2. Guide — `api/media_processor_api/using_media_processor/index.md`

```markdown
---
title: Using the MediaProcessor API
slug: Web/API/MediaProcessor_API/Using_MediaProcessor
page-type: guide
browser-compat: api.MediaProcessor
---

{{DefaultAPISidebar("MediaProcessor API")}}{{securecontext_header}}

The [MediaProcessor API](/en-US/docs/Web/API/MediaProcessor_API)
permite construir pipelines de processamento de mídia em tempo real.
Este guia cobre os três cenários mais comuns.

## Decoding and rendering video frames

Para exibir frames individuais em um `<canvas>`:

```js
const decoder = new MediaDecoder({ codec: 'h264' });
const canvas = document.querySelector('canvas');
const ctx = canvas.getContext('2d');

async function playStream(readableStream) {
  const reader = readableStream.getReader();

  while (true) {
    const { done, value } = await reader.read();
    if (done) break;

    const frame = decoder.decode(value);
    ctx.drawImage(frame, 0, 0);
    frame.close();
  }
}
```

{{EmbedLiveSample("Decoding_and_rendering_video_frames", 640, 300)}}

## Transcoding between codecs

Decodifique de um codec e re-codifique para outro:

```js
async function transcode(inputStream, targetCodec) {
  const decoder = new MediaDecoder({ codec: 'vp9' });
  const encoder = new MediaEncoder({ codec: targetCodec, bitrate: 1_000_000 });

  const reader = inputStream.getReader();
  const chunks = [];

  while (true) {
    const { done, value } = await reader.read();
    if (done) break;

    const raw = decoder.decode(value);
    const encoded = encoder.encode(raw);
    chunks.push(encoded);
    raw.close();
  }

  return new Blob(chunks, { type: `video/${targetCodec}` });
}
```

{{EmbedLiveSample("Transcoding_between_codecs", 640, 300)}}

## Building a processing pipeline

Encadeie transformações com `MediaProcessorTransform`:

```js
class GrayscaleTransform extends MediaProcessorTransform {
  async transform(frame, controller) {
    const { data, width, height } = frame;
    const gray = new Uint8Array(width * height);

    for (let i = 0; i < data.length; i += 4) {
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      gray[i / 4] = 0.299 * r + 0.587 * g + 0.114 * b;
    }

    const output = new RawVideoFrame(gray, {
      width,
      height,
      format: 'Grayscale8',
    });

    controller.enqueue(output);
    frame.close();
  }
}

const pipeline = new MediaProcessorPipeline()
  .pipeThrough(new GrayscaleTransform())
  .pipeThrough(new MediaEncoder({ codec: 'vp8' }));
```

{{EmbedLiveSample("Building_a_processing_pipeline", 640, 300)}}

## See also

- [MediaProcessor API overview](/en-US/docs/Web/API/MediaProcessor_API)
- {{DOMxRef("MediaDecoder")}}
- {{DOMxRef("MediaEncoder")}}
- {{DOMxRef("MediaProcessorTransform")}}
```

---

## 3. Interface — `api/MediaDecoder/index.md`

```markdown
---
title: MediaDecoder
slug: Web/API/MediaDecoder
page-type: web-api-interface
status: [experimental]
browser-compat: api.MediaDecoder
spec-urls: https://mediaprocessor.spec.whatwg.org/#mediadecoder
---

{{APIRef("MediaProcessor API")}}{{securecontext_header}}{{AvailableInWorkers("window_and_dedicated")}}{{SeeCompatTable}}

A interface **`MediaDecoder`** decodifica fluxos de mídia encoded em
frames raw ({{DOMxRef("RawVideoFrame")}} ou {{DOMxRef("RawAudioFrame")}}).
Ela é o ponto de entrada para o pipeline de decodificação da
[MediaProcessor API](/en-US/docs/Web/API/MediaProcessor_API).

## Constructor

- {{DOMxRef("MediaDecoder.MediaDecoder", "MediaDecoder()")}}
  - : Cria uma nova instância de `MediaDecoder` com a configuração
    especificada.

## Instance properties

- {{DOMxRef("MediaDecoder.codec")}} {{ReadOnlyInline}}
  - : O código de codec usado na decodificação (ex: `"h264"`, `"vp9"`).
- {{DOMxRef("MediaDecoder.configuredColorSpace")}} {{ReadOnlyInline}}
  - : O espaço de cor configurado para a saída (ex: `"BT.709"`).
- {{DOMxRef("MediaDecoder.state")}} {{ReadOnlyInline}}
  - : O estado atual do decodificador (`"configured"`, `"decoding"`,
    `"closed"`, `"error"`).

## Instance methods

- {{DOMxRef("MediaDecoder.decode()")}}
  - : Decodifica um {{DOMxRef("EncodedMediaChunk")}} e retorna um frame raw.
- {{DOMxRef("MediaDecoder.flush()")}}
  - : Finaliza a decodificação e descarrega frames pendentes.
- {{DOMxRef("MediaDecoder.close()")}}
  - : Libera recursos do decodificador.

## Events

- {{DOMxRef("MediaDecoder.framedecoded_event", "framedecoded")}}
  - : Disparado quando um frame é decodificado com sucesso.
- {{DOMxRef("MediaDecoder.error_event", "error")}}
  - : Disparado quando ocorre um erro de decodificação.

## Examples

### Basic usage

```js
const decoder = new MediaDecoder({ codec: 'av1', width: 1920, height: 1080 });

decoder.addEventListener('framedecoded', (event) => {
  const frame = event.frame;
  postMessage(frame); // Envia para a Window
  frame.close();
});

fetch('/video.av1')
  .then((response) => response.body)
  .then((stream) => {
    const reader = stream.getReader();
    return new ReadableStream({
      async pull(controller) {
        const { done, value } = await reader.read();
        if (done) {
          decoder.flush();
          controller.close();
          return;
        }
        decoder.decode(new EncodedMediaChunk(value));
        controller.enqueue(value);
      },
    });
  });
```

{{EmbedLiveSample("Basic_usage", 640, 300)}}

## Specifications

{{Specifications}}

## Browser compatibility

{{Compat}}

## See also

- {{DOMxRef("MediaEncoder")}}
- {{DOMxRef("RawVideoFrame")}}
- [Using the MediaProcessor API](/en-US/docs/Web/API/MediaProcessor_API/Using_MediaProcessor)
```

---

## 4. Method — `api/MediaDecoder/decode/index.md`

```markdown
---
title: "MediaDecoder.decode()"
slug: Web/API/MediaDecoder/decode
page-type: web-api-instance-method
status: [experimental]
browser-compat: api.MediaDecoder.decode
---

{{APIRef("MediaProcessor API")}}{{securecontext_header}}

O método **`decode()`** da interface {{DOMxRef("MediaDecoder")}}
decodifica um {{DOMxRef("EncodedMediaChunk")}} e retorna o frame raw
correspondente.

## Syntax

```js-nolint
decode(chunk)
```

### Parameters

- `chunk`
  - : Um {{DOMxRef("EncodedMediaChunk")}} contendo dados de mídia encoded.

### Return value

Um {{DOMxRef("RawVideoFrame")}} ou {{DOMxRef("RawAudioFrame")}},
dependendo do tipo de mídia configurado.

### Exceptions

- `InvalidStateError` {{domxref("DOMException")}}
  - : Lançada se o decodificador estiver no estado `"closed"`.
- `DataError` {{domxref("DOMException")}}
  - : Lançada se o `chunk` contiver dados corrompidos ou inválidos.
- `NotSupportedError` {{domxref("DOMException")}}
  - : Lançada se o codec do chunk não corresponder ao codec configurado.

## Examples

### Decoding a single chunk

```js
const decoder = new MediaDecoder({ codec: 'h264' });

try {
  const rawFrame = decoder.decode(encodedChunk);
  console.log('Decoded frame:', rawFrame.width, 'x', rawFrame.height);
  rawFrame.close();
} catch (error) {
  console.error('Decode failed:', error.name, error.message);
}
```

{{EmbedLiveSample("Decoding_a_single_chunk", 640, 150)}}

## Specifications

{{Specifications}}

## Browser compatibility

{{Compat}}

## See also

- {{DOMxRef("MediaDecoder")}}
- {{DOMxRef("MediaEncoder.encode()")}}
- {{DOMxRef("EncodedMediaChunk")}}
```

---

