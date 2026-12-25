# Local GPU image generation

Open **AI settings**, select **Local GPU**, and choose a Bonsai checkpoint.
Open a book and press **Re-imagine**. The first generation asks for consent
to download model files. No cloud API key is required for this provider.

The browser needs WebGPU, enough GPU memory, and several GB of free storage.
Use HTTPS or localhost. Browser and GPU support varies. The runtime checks
availability before loading the model. Downloads are cached by the runtime
in browser storage and may be evicted by the browser.

The app uses a lazy-loaded Diffusers.js preview and CPU offloading to reduce
peak GPU memory. Offloading can make generation slower. Use **Release GPU
memory** in AI settings to unload the pipeline. It does not delete cached files.
The model may need to be downloaded again if browser storage is cleared.

The generated image is saved with the book in the existing local library.
The checkpoint is downloaded separately and is not included in book backups.
The desktop Rust app does not include this feature.
