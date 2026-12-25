# Desktop local image generation

In the reader, open **AI settings**, choose **Local GPU**, and select
**Connect / Done**. Press **Re-imagine** to generate and save a page image.

The first generation downloads a pinned stable-diffusion.cpp runtime and
the SD Turbo Q4_0 GGUF model (about 1.85 GB). Python and PyTorch are no
longer required. The runtime download is roughly 21–49 MB on supported
platforms. Extracted files take additional space. Downloads are checked
against SHA-256 hashes.

Automatic runtime downloads target Windows x86-64 (Vulkan), Linux x86-64
(Ubuntu 24.04 Vulkan build), and Apple Silicon macOS (Metal). GPU drivers
and compatible system libraries are still required. Other platforms can
use an existing compatible `sd-cli` by setting `WONDERFOLIO_SD_CLI` to
its executable path before starting WonderFolio. The runtime may use CPU
when no GPU backend is available.

Files are cached under `local-ai/` in the WonderFolio data folder. A failed
download restarts on the next attempt. Model files are separate from book
backups. The reader loading dialog stays open during setup and generation,
and the reader debug log records stages and errors.

The local preset uses SD Turbo at 512×512 with four Euler ancestral steps.
If a GPU produces noisy images, select **SD Turbo Q4 · CPU compatibility**
in the reader's model dropdown and re-imagine the page. CPU generation is
slower. Existing saved images remain unchanged until regenerated.

The Q4 model is a community conversion of SD Turbo. Review its
[model card and license](https://huggingface.co/samoudi/sd-turbo-gguf)
and the [native runtime](https://github.com/leejet/stable-diffusion.cpp)
before distributing it. The web app uses a separate runtime.
