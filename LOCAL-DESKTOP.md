# Desktop local scene generation

Open **AI settings → Local AI**, select an image preset, then click
**Connect / Done** and **Re-imagine** in the reader.
No Ollama, Python, API key, or separate server is required.

WonderFolio downloads pinned native llama.cpp and stable-diffusion.cpp runtimes
and their models on first use. Qwen 2.5 1.5B Instruct Q4_K_M (about 1.12 GB)
extracts location, setting, visible people and their positions and poses,
action, lighting, objects, and composition from the full page as JSON.
WonderFolio converts the JSON into an image-model-specific visual prompt.
The debug log includes the extracted scene and final prompt.

The default SD Turbo Q4 preset (about 1.85 GB) uses 512×512, four Euler
ancestral steps and CFG 1.0. CPU and GPU auto presets are available.

For a higher-resolution option, select **FLUX.3 Klein Q4** in AI settings.
Review the [FLUX Kommunity License](https://huggingface.co/black-forest-labs/flux-3-image-klein/blob/main/LICENSE.md)
and confirm your choice before connecting. First use downloads about
6.35 GB of additional weights, including the Qwen3-VL text encoder and
FLUX.2 VAE. The preset uses 1024×768, 16 Euler steps and CFG 1.0.
CPU generation can be very slow. GPU auto requires a compatible runtime
and sufficient memory. The existing SD Turbo preset remains available.

Models and runtimes are cached in `local-ai/` under the WonderFolio data
folder. Downloads are checked against SHA-256. A failed download restarts on
the next attempt. Book backups do not include these model files. The reader
loading dialog stays open during setup and generation, and the debug log
records stages and errors. Existing images remain unchanged until regenerated.

Automatic llama.cpp downloads cover Windows x64/ARM64, Linux x64/ARM64 and
Apple Silicon macOS. Set `WONDERFOLIO_LLAMA_CLI` to a compatible
`llama-completion` executable for other platforms. The SD runtime is
automatically available on Windows x64, Linux x64 and Apple Silicon macOS.
Set `WONDERFOLIO_SD_CLI` to a compatible `sd-cli` executable for other
platforms. GPU execution requires compatible drivers and libraries.

Review the [Qwen model card](https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF),
[SD Turbo model card and license](https://huggingface.co/samoudi/sd-turbo-gguf),
[llama.cpp](https://github.com/ggml-org/llama.cpp), and
[stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp)
before distributing models or runtimes. The web app uses a separate runtime.
See the [FLUX.3 runtime instructions](https://github.com/leejet/stable-diffusion.cpp/blob/master/docs/models/flux3.md)
and [quantized weights](https://huggingface.co/leejet/flux-3-image-klein-GGUF).

## DeepL page translation

In the desktop reader, click **Translate · DeepL**, enter a DeepL API key,
choose a target language, and click **Translate**. The key is kept in memory
for the current reader session. Translation text is cached beside the book
using its page number and target language, and can be reopened without another
API request. Click **Original** to show the source page again.

The app selects DeepL's Free API endpoint for keys ending in `:fx`; other keys
use the Pro endpoint. DeepL blocks requests made directly by browser apps, so
this feature currently works in the native desktop app. The web build needs a
server-side translation endpoint before it can offer the same feature.
