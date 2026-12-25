export const models = {
  'Local GPU': [
    ['Bonsai Image · 1-bit (local)', 'prism-ml/bonsai-image-binary-4B-mlx-1bit'],
    ['Bonsai Image · 2-bit (local)', 'prism-ml/bonsai-image-ternary-4B-mlx-2bit'],
  ],
  OpenAI: [
    ['GPT Image 2.6 Flare', 'gpt-image-2.6-flare'],
    ['GPT Image 2.6 Sunburst', 'gpt-image-2.6-sunburst'],
  ],
  Gemini: [
    ['Nano Banana 3', 'gemini-nano-banana-3'],
    ['Nano Banana 2.1', 'gemini-nano-banana-2.1'],
    ['Nano Banana 2 Lite', 'gemini-3.1-flash-lite-image'],
  ],
  'Meta Muse': [
    ['Muse Image 2', 'muse-image-2.0'],
    ['Muse Image 1', 'muse-image-1.0'],
  ],
};

let localPipeline;
let localModel;

export async function releaseLocalModel() {
  if (localPipeline) await localPipeline.dispose();
  localPipeline = undefined;
  localModel = undefined;
}

async function generateLocally(model, prompt, progress) {
  if (!globalThis.navigator?.gpu) {
    throw new Error('Local generation requires a WebGPU-capable browser and GPU.');
  }
  const { DiffusionPipeline } = await import('@huggingface/diffusers');
  if (!localPipeline || localModel !== model) {
    progress?.('Checking GPU availability…');
    const { ok, reason } = await DiffusionPipeline.checkAvailability(model);
    if (!ok) throw new Error(reason || 'This GPU cannot run the selected model.');
    await releaseLocalModel();
    localPipeline = await DiffusionPipeline.from_pretrained(model, {
      device_map: 'cpu',
      progress_callback: ({ component, loaded, total }) => {
        const percent = total && loaded != null ? ` ${Math.floor(loaded / total * 100)}%` : '';
        progress?.(`Loading ${component || 'model'}${percent}…`);
      },
    });
    localPipeline.enable_model_cpu_offload();
    localModel = model;
  }
  const { images } = await localPipeline({
    prompt, width: 768, height: 512, num_inference_steps: 4,
    progress_callback: (stage, step, total) => {
      progress?.(stage === 'denoise' && total ? `Generating image ${step} / ${total}…` : `Generating: ${stage}…`);
    },
  });
  if (!images?.[0]) throw new Error('The local model returned no image.');
  return images[0].toBlob();
}

export function geminiImage(data) {
  const blocks = (data.steps ?? []).filter(step => step.type === 'model_output')
    .flatMap(step => step.content ?? []).reverse();
  return blocks.find(block => block.type === 'image' && block.data)?.data ?? data.output_image?.data;
}

export async function generateImage({ provider, model, key, title, page, progress }) {
  const prompt = `Create a cinematic landscape illustration for this book page. No lettering or captions. Compose for use as a full-screen reading background.\n\nBook title: ${title}\n\nPage text:\n${page}`;
  if (provider === 'Local GPU') return generateLocally(model, prompt, progress);
  if (!key) throw new Error('Connect an API key in AI settings first.');
  if (provider === 'OpenAI' && prompt.length > 32000) throw new Error('Page exceeds the OpenAI image prompt limit.');
  const openai = provider === 'OpenAI';
  const meta = provider === 'Meta Muse';
  const response = await fetch(meta
    ? 'https://api.meta.ai/v1/images/generations' : openai
    ? 'https://api.openai.com/v1/images/generations'
    : 'https://generativelanguage.googleapis.com/v1beta/interactions', {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      ...(openai || meta ? { Authorization: `Bearer ${key}` } : { 'x-goog-api-key': key, 'Api-Revision': '2026-05-20' }),
    },
    body: JSON.stringify(meta
      ? { model, prompt, size: '1280x720', n: 1, output_format: 'png', response_format: 'b64_json' }
      : openai
      ? { model, prompt, size: '1536x1024', n: 1 }
      : { model, input: [{ type: 'text', text: prompt }],
          response_format: { type: 'image', mime_type: 'image/png', aspect_ratio: '16:9', image_size: '1K' } }),
  });
  const data = await response.json();
  if (!response.ok) throw new Error(`${provider} HTTP ${response.status}: ${data.error?.code ?? data.error?.status ?? 'Request failed'}`);
  const encoded = openai || meta ? data.data?.[0]?.b64_json : geminiImage(data);
  if (!encoded) throw new Error('The provider returned no image.');
  const bytes = Uint8Array.from(atob(encoded), char => char.charCodeAt(0));
  return new Blob([bytes], { type: 'image/png' });
}
