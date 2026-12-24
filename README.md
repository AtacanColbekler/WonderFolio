# WonderFolio

A desktop book reader built with Rust and egui.

## Reading and illustrations

Open a PDF, EPUB, or TXT file from the upload screen. Use the page controls or arrow keys to navigate. **Re-imagine** sends the current page's full extracted text to the OpenAI Image API and saves the resulting illustration as that page's background. Click it again to replace the illustration.

The connection dialog accepts an OpenAI API key. A ChatGPT subscription does not include API billing. Create a key at https://platform.openai.com/api-keys or set `OPENAI_API_KEY` before launching. Keys entered in the dialog are kept in memory for the current run. Image requests may incur API charges.

Books, page positions, and PNG illustrations are stored in the WonderFolio application data directory. On Linux this is `$XDG_DATA_HOME/WonderFolio` or `~/.local/share/WonderFolio`. Set `WONDERFOLIO_DATA_DIR` to use another directory. After signing in again, the last book resumes at its saved page. Signing out clears the automatic resume entry while retaining the local book and images.

Scanned PDF pages without selectable text require OCR before they can be illustrated.

## Troubleshooting Re-imagine

In the reader, select **Debug log** at the top. Copy the recent log or its path and share it when reporting a problem. The log records click, connection, HTTP status, request ID, and image-save stages. It excludes API keys and page text.

On Linux, you can also run `tail -f ~/.local/share/WonderFolio/reader.log` while using the app. If `XDG_DATA_HOME` or `WONDERFOLIO_DATA_DIR` is set, use the path shown in the log window instead. Messages also appear in the terminal when launching with `cargo run`.
