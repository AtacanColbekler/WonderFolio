# WonderFolio

A desktop book reader built with Rust and egui.

## Reading and illustrations

Open a PDF, EPUB, or TXT file from the upload screen. Imported books are copied into the app data folder and appear under **My books**, even if the original files are moved or deleted. Use the page controls or arrow keys to navigate. **Re-imagine** sends the book title and current page's full extracted text to the selected image provider and saves the resulting illustration as that page's background. Click it again to replace the illustration.

Open **AI settings** to choose OpenAI or Gemini and enter the corresponding API key. Once connected, use the model dropdown beside **Re-imagine** to switch image models. Create keys at https://platform.openai.com/api-keys or https://aistudio.google.com/apikey. Alternatively, set `OPENAI_API_KEY` or `GEMINI_API_KEY` before launching. Keys entered in the dialog are kept in memory for the current run. API requests may incur charges separately from chat subscriptions.

Books, page positions, and PNG illustrations are stored in the WonderFolio application data directory. On Linux this is `$XDG_DATA_HOME/WonderFolio` or `~/.local/share/WonderFolio`. Set `WONDERFOLIO_DATA_DIR` to use another directory. After signing in again, the last book resumes at its saved page. Signing out clears the automatic resume entry while retaining all local books and images. Back up the entire WonderFolio data folder to move the bookshelf, progress, and illustrations to another computer. API keys are not included.

Scanned PDF pages without selectable text require OCR before they can be illustrated.

## Troubleshooting Re-imagine

In the reader, select **Debug log** at the top. Copy the recent log or its path and share it when reporting a problem. The log records click, connection, HTTP status, request ID, and image-save stages. It excludes API keys and page text.

On Linux, you can also run `tail -f ~/.local/share/WonderFolio/reader.log` while using the app. If `XDG_DATA_HOME` or `WONDERFOLIO_DATA_DIR` is set, use the path shown in the log window instead. Messages also appear in the terminal when launching with `cargo run`.
