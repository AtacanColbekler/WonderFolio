# WonderFolio

I created this app to enrich readers’ imaginations and bring science-fiction stories to life through visual storytelling.

As a passionate fan of science fiction, when reading a novel that has already been adapted into a movie, I often find myself feeling that something is missing. The images and interpretations presented on screen can sometimes limit the reader’s own imagination rather than expand it.

That feeling inspired this idea: **What if readers could experience the story visually while still allowing their imagination to lead the way?**

This app was born from that vision—to bridge the gap between reading and visual storytelling, helping readers explore the worlds, characters, and events of their favorite books in a more immersive way.

## FUTURE Plannings 
Give reader a chance to change Image Generation Results by providing supportive words like time, place, design of environment or character lookings by dropdown selections.


## Setup Guide
1) This setup contains two parts data folder placement and an apps executable file.

I am placing my test data folder. put this under 
https://mega.nz/file/1ecBzLTT#MP_Tk4JnVbMiHZnUwr_IEWtv6BGdAT4tIej6lEvPR8U

.
- Linux: ~/.local/share/WonderFolio/
- Windows: %LOCALAPPDATA%\WonderFolio\
- macOS: ~/Library/Application Support/WonderFolio/
It contains books, saved pages, and generated images.

2) Run your app and login.

login: test@test.com
Password: test



















Open a PDF, EPUB, or TXT file from the upload screen. Imported books are copied into the app data folder and appear under **My books**, even if the original files are moved or deleted. Use the page controls or arrow keys to navigate. **Re-imagine** sends the book title and current page's full extracted text to the selected image provider and saves the resulting illustration as that page's background. Click it again to replace the illustration.

Open **AI settings** to choose OpenAI or Gemini and enter the corresponding API key. Once connected, use the model dropdown beside **Re-imagine** to switch image models. Create keys at https://platform.openai.com/api-keys or https://aistudio.google.com/apikey. Alternatively, set `OPENAI_API_KEY` or `GEMINI_API_KEY` before launching. Keys entered in the dialog are kept in memory for the current run. API requests may incur charges separately from chat subscriptions.

Books, page positions, and PNG illustrations are stored in the WonderFolio application data directory. On Linux this is `$XDG_DATA_HOME/WonderFolio` or `~/.local/share/WonderFolio`. Set `WONDERFOLIO_DATA_DIR` to use another directory. After signing in again, the last book resumes at its saved page. Signing out clears the automatic resume entry while retaining all local books and images. Back up the entire WonderFolio data folder to move the bookshelf, progress, and illustrations to another computer. API keys are not included.

Scanned PDF pages without selectable text require OCR before they can be illustrated.

## Troubleshooting Re-imagine

In the reader, select **Debug log** at the top. Copy the recent log or its path and share it when reporting a problem. The log records click, connection, HTTP status, request ID, and image-save stages. It excludes API keys and page text.

On Linux, you can also run `tail -f ~/.local/share/WonderFolio/reader.log` while using the app. If `XDG_DATA_HOME` or `WONDERFOLIO_DATA_DIR` is set, use the path shown in the log window instead. Messages also appear in the terminal when launching with `cargo run`.

## Browser app

The web version lives in `web/` and builds independently of the Rust desktop app. It supports PDF, EPUB and TXT reading, page illustrations, OpenAI/Gemini model selection, image-only view, and a blocking generation indicator.

### Run locally

Install Node.js 24 and pnpm 11, then from the repository root run

```bash
pnpm --dir web install --frozen-lockfile
pnpm --dir web dev
```

Open the localhost address printed by Vite. To produce a static build, run

```bash
pnpm --dir web build
```

The output is in `web/dist/`. Serve that directory over HTTPS (or localhost for development). Browser books, progress, and images are stored in IndexedDB for the site. Use **Export backup** and **Restore backup** on the bookshelf to move them between browsers or computers. Desktop and browser storage formats are separate. API keys remain in memory for the current tab and are never included in backups.

### Publish with GitHub Pages

1. Push this repository, including `web/` and `.github/workflows/web.yml`, to GitHub.
2. In the repository, open **Settings → Pages → Build and deployment** and choose **GitHub Actions** as the source.
3. Open **Actions → Publish WonderFolio Web → Run workflow**. The workflow also runs on relevant pushes to `main`.
4. Open the deployment URL shown in the workflow or Pages settings.

The browser sends the selected page text and book title directly to the chosen AI provider when the user requests an illustration. Each user supplies their own API key and may incur provider charges. Provider access and browser CORS policies must allow the request.
