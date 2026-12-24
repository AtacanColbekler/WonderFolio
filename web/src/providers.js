export const models = {
  OpenAI: [
    ['GPT Image 2.6 Flare', 'gpt-image-2.6-flare'],
    ['GPT Image 2.6 Sunburst', 'gpt-image-2.6-sunburst'],
  ],
  Gemini: [
    ['Nano Banana 3', 'gemini-nano-banana-3'],
    ['Nano Banana 2.1', 'gemini-nano-banana-2.1'],
    ['Nano Banana 2 Lite', 'gemini-3.1-flash-lite-image'],
  ],
};

export function geminiImage(data) {
  const blocks = (data.steps ?? []).filter(step => step.type === 'model_output')
    .flatMap(step => step.content ?? []).reverse();
  return blocks.find(block => block.type === 'image' && block.data)?.data ?? data.output_image?.data;
}

export async function generateImage({ provider, model, key, title, page }) {
  if (!key) throw new Error('Connect an API key in AI settings first.');
  const prompt = `Create a cinematic landscape illustration for this book page. No lettering or captions. Compose for use as a full-screen reading background.\n\nBook title: ${title}\n\nPage text:\n${page}`;
  if (provider === 'OpenAI' && prompt.length > 32000) throw new Error('Page exceeds the OpenAI image prompt limit.');
  const openai = provider === 'OpenAI';
  const response = await fetch(openai
    ? 'https://api.openai.com/v1/images/generations'
    : 'https://generativelanguage.googleapis.com/v1beta/interactions', {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      ...(openai ? { Authorization: `Bearer ${key}` } : { 'x-goog-api-key': key, 'Api-Revision': '2026-05-20' }),
    },
    body: JSON.stringify(openai
      ? { model, prompt, size: '1536x1024', n: 1 }
      : { model, input: [{ type: 'text', text: prompt }],
          response_format: { type: 'image', mime_type: 'image/png', aspect_ratio: '16:9', image_size: '1K' } }),
  });
  const data = await response.json();
  if (!response.ok) throw new Error(`${provider} HTTP ${response.status}: ${data.error?.code ?? data.error?.status ?? 'Request failed'}`);
  const encoded = openai ? data.data?.[0]?.b64_json : geminiImage(data);
  if (!encoded) throw new Error('The provider returned no image.');
  const bytes = Uint8Array.from(atob(encoded), char => char.charCodeAt(0));
  return new Blob([bytes], { type: 'image/png' });
}
