import { extractPages } from './books.js';
import { storage, bookId } from './storage.js';
import { models, generateImage, releaseLocalModel } from './providers.js';
import { exportBackup, importBackup } from './backup.js';
import scene from '../../assets/scene.jpg';
import './style.css';

const root = document.querySelector('#app');
const state = {
  books: [], book: null, imageOnly: false, busy: '', error: '', notice: '',
  provider: 'OpenAI', model: { OpenAI: 0, Gemini: 0, 'Meta Muse': 0, 'Local GPU': 0 },
  keys: { OpenAI: '', Gemini: '', 'Meta Muse': '' },
  settings: false,
};
const approvedLocalModels = new Set();
let backgroundUrl;
document.documentElement.style.setProperty('--scene', `url("${scene}")`);

function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  if (className) node.className = className;
  return node;
}
function button(text, action, className = '') {
  const node = element('button', text, className);
  node.type = 'button';
  node.disabled = Boolean(state.busy);
  node.addEventListener('click', action);
  return node;
}
function report(error) {
  state.error = error?.message || String(error);
  state.busy = '';
  render();
}
async function refreshBooks() { state.books = await storage.books(); }
async function openBook(id) {
  try {
    const book = await storage.book(id);
    if (!book) throw new Error('Saved book not found.');
    await storage.setLast(id);
    state.book = book;
    state.imageOnly = false;
    state.error = '';
    render();
  } catch (error) { report(error); }
}
async function importFile(file) {
  if (!file) return;
  state.busy = 'Importing book…'; state.error = ''; render();
  try {
    const id = await bookId(file);
    let book = await storage.book(id);
    if (!book) {
      const { type, pages } = await extractPages(file, (n, total) => {
        const progress = document.querySelector('.busy-label');
        if (progress) progress.textContent = `Extracting page ${n} / ${total}`;
      });
      book = { id, title: file.name.replace(/\.[^.]+$/, ''), type, file, pages, page: 0, images: {} };
      await storage.save(book);
    }
    await storage.setLast(id);
    await refreshBooks();
    state.book = book; state.imageOnly = false; state.busy = '';
    render();
  } catch (error) { report(error); }
}
async function goPage(page) {
  if (state.busy || !state.book) return;
  const book = state.book;
  const next = Math.max(0, Math.min(book.pages.length - 1, page));
  if (next === book.page) return;
  try {
    const updated = { ...book, page: next };
    await storage.save(updated);
    state.book = updated; state.error = ''; state.notice = '';
    render();
  } catch (error) { report(error); }
}
async function reimagine() {
  if (state.busy || !state.book) return;
  if (state.provider !== 'Local GPU' && !state.keys[state.provider]) { state.settings = true; render(); return; }
  const model = models[state.provider][state.model[state.provider]][1];
  if (state.provider === 'Local GPU' && !approvedLocalModels.has(model)) {
    if (!confirm('Local generation downloads several GB of model files on first use and uses your GPU. Continue?')) return;
    approvedLocalModels.add(model);
  }
  const book = state.book;
  const page = book.pages[book.page];
  if (!page.trim()) { report(new Error('This page has no selectable text. Scanned PDFs need OCR.')); return; }
  state.busy = 'Re-imagining this page…'; state.error = ''; state.notice = ''; render();
  try {
    const image = await generateImage({
      provider: state.provider, model,
      key: state.keys[state.provider], title: book.title, page,
      progress: message => {
        const label = document.querySelector('.busy-label');
        if (label) label.textContent = message;
      },
    });
    const updated = { ...book, images: { ...book.images, [book.page]: image } };
    await storage.save(updated);
    state.book = updated;
    state.busy = ''; state.notice = 'Illustration saved.';
    await refreshBooks();
    render();
  } catch (error) { report(error); }
}

function settingsDialog() {
  const dialog = element('dialog', null, 'settings-dialog');
  dialog.append(element('h2', 'AI settings'));
  dialog.append(element('p', 'Cloud providers receive the book title and page text and may incur charges. Local GPU generates on this device after downloading model files.', 'muted'));
  const provider = element('select');
  for (const name of Object.keys(models)) provider.add(new Option(name, name));
  provider.value = state.provider;
  const model = element('select');
  const key = element('input'); key.type = 'password'; key.autocomplete = 'off';
  function update() {
    model.replaceChildren(...models[state.provider].map(([label], i) => new Option(label, String(i))));
    model.value = String(state.model[state.provider]);
    const local = state.provider === 'Local GPU';
    key.value = state.keys[state.provider] || '';
    key.placeholder = `${state.provider} API key`;
    keyField.hidden = local;
    link.hidden = local;
    disconnect.hidden = local;
    unload.hidden = !local;
    keyNote.textContent = local ? 'Requires WebGPU and several GB of storage. No API key needed.' : 'Keys are kept in memory for this tab only.';
    if (!local) link.href = {
      OpenAI: 'https://platform.openai.com/api-keys',
      Gemini: 'https://aistudio.google.com/apikey',
      'Meta Muse': 'https://dev.meta.ai/',
    }[state.provider];
  }
  const link = element('a', 'Create API key ↗'); link.target = '_blank'; link.rel = 'noopener noreferrer';
  const field = (label, control) => { const wrap = element('label', label); wrap.append(control); return wrap; };
  provider.onchange = () => {
    if (state.provider !== 'Local GPU') state.keys[state.provider] = key.value.trim();
    state.provider = provider.value; update();
  };
  model.onchange = () => { state.model[state.provider] = Number(model.value); };
  const keyField = field('API key', key);
  const keyNote = element('p', '', 'muted small');
  const actions = element('div', null, 'actions');
  const disconnect = button('Disconnect', () => { key.value = ''; state.keys[state.provider] = ''; }, 'secondary');
  const unload = button('Release GPU memory', async () => {
    try {
      await releaseLocalModel();
      keyNote.textContent = 'GPU memory released. Cached model files may remain on this device.';
    } catch (error) {
      keyNote.textContent = error.message;
    }
  }, 'secondary');
  dialog.append(field('Provider', provider), field('Image model', model), keyField, link, keyNote);
  actions.append(disconnect, unload,
    button('Done', () => {
      if (state.provider !== 'Local GPU') state.keys[state.provider] = key.value.trim(); state.settings = false;
      dialog.close(); render();
    }, 'primary'));
  dialog.append(actions);
  dialog.addEventListener('cancel', () => { state.settings = false; render(); });
  update();
  return dialog;
}

function header() {
  const bar = element('header', null, 'topbar');
  const brand = element('div', null, 'brand');
  brand.append(element('span', '✦', 'brand-mark'), element('span', 'WonderFolio'));
  bar.append(brand, button('AI settings', () => { state.settings = true; render(); }, 'secondary'));
  return bar;
}
function library() {
  const main = element('main', null, 'library');
  const hero = element('section', null, 'hero');
  hero.append(element('div', 'YOUR READING SPACE', 'eyebrow'),
    element('h1', 'Stories, imagined anew.'),
    element('p', 'Read your books page by page and turn each scene into an illustration.', 'lead'));
  const input = element('input'); input.type = 'file'; input.accept = '.pdf,.epub,.txt'; input.hidden = true;
  input.onchange = () => importFile(input.files[0]);
  const drop = element('div', null, 'dropzone');
  drop.append(element('span', '▤', 'book-icon'), element('h2', 'Add a book'),
    element('p', 'Drop a PDF, EPUB or TXT here', 'muted'),
    button('Choose file', () => input.click(), 'primary'), input);
  drop.ondragover = event => { event.preventDefault(); drop.classList.add('dragging'); };
  drop.ondragleave = () => drop.classList.remove('dragging');
  drop.ondrop = event => { event.preventDefault(); drop.classList.remove('dragging'); importFile(event.dataTransfer.files[0]); };
  hero.append(drop); main.append(hero);
  const shelf = element('section', null, 'shelf');
  shelf.append(element('div', 'COLLECTION', 'eyebrow'), element('h2', 'My books'));
  const backupActions = element('div', null, 'actions backup-actions');
  const backupInput = element('input'); backupInput.type = 'file'; backupInput.accept = '.zip'; backupInput.hidden = true;
  backupInput.onchange = async () => {
    if (!backupInput.files[0]) return;
    state.busy = 'Restoring backup…'; state.error = ''; render();
    try {
      const added = await importBackup(backupInput.files[0]);
      await refreshBooks(); state.busy = '';
      state.notice = `Restored ${added} book(s). Existing books were kept.`; render();
    } catch (error) { await refreshBooks().catch(() => {}); report(error); }
  };
  backupActions.append(
    button('Export backup', async () => {
      state.busy = 'Preparing backup…'; state.error = ''; render();
      try { await exportBackup(); state.busy = ''; render(); } catch (error) { report(error); }
    }, 'secondary'),
    button('Restore backup', () => backupInput.click(), 'secondary'), backupInput);
  shelf.append(backupActions);

  if (!state.books.length) shelf.append(element('p', 'Your saved books will appear here.', 'muted'));
  const grid = element('div', null, 'book-grid');
  for (const book of [...state.books].sort((a, b) => a.title.localeCompare(b.title))) {
    const card = element('article', null, 'book-card');
    card.append(element('span', book.type.toUpperCase(), 'tag'), element('h3', book.title),
      element('p', `Page ${book.page + 1} of ${book.pages.length}`, 'muted'),
      button('Read book →', () => openBook(book.id), 'secondary'));
    grid.append(card);
  }
  shelf.append(grid); main.append(shelf);
  return main;
}
function reader() {
  const book = state.book;
  const image = book.images?.[book.page];
  if (image) {
    backgroundUrl = URL.createObjectURL(image);
    const background = element('div', null, `page-background ${state.imageOnly ? 'undimmed' : ''}`);
    background.style.backgroundImage = `url("${backgroundUrl}")`;
    root.append(background);
  }
  if (state.imageOnly && image) {
    const controls = element('div', null, 'image-controls');
    controls.append(button('Show reader · Esc', () => { state.imageOnly = false; render(); }, 'secondary'));
    root.append(controls); return;
  }
  const top = element('header', null, 'topbar reader-bar');
  top.append(button('← My books', async () => {
    try { state.book = null; state.error = ''; state.notice = ''; await storage.setLast(null); await refreshBooks(); render(); }
    catch (error) { report(error); }
  }, 'secondary'), element('span', book.title, 'reader-title'));
  const tools = element('div', null, 'actions');
  if (image) tools.append(button('Show image', () => { state.imageOnly = true; render(); }, 'secondary'));
  tools.append(button('AI settings', () => { state.settings = true; render(); }, 'secondary'));
  top.append(tools); root.append(top);
  const main = element('main', null, 'reader');
  const panel = element('article', null, 'reading-panel');
  panel.append(element('div', `PAGE ${book.page + 1} / ${book.pages.length}`, 'eyebrow'),
    element('div', book.pages[book.page] || 'No selectable text on this page. Scanned PDFs need OCR.', 'page-text'));
  main.append(panel);
  const footer = element('footer', null, 'reader-footer');
  const previous = button('← Previous', () => goPage(book.page - 1), 'secondary');
  previous.disabled ||= book.page === 0;
  const next = button('Next →', () => goPage(book.page + 1), 'secondary');
  next.disabled ||= book.page + 1 >= book.pages.length;
  footer.append(previous, element('span', `${book.page + 1} / ${book.pages.length}`, 'muted'), next);
  if (state.provider === 'Local GPU' || state.keys[state.provider]) {
    const select = element('select');
    models[state.provider].forEach(([label], i) => select.add(new Option(label, String(i))));
    select.value = String(state.model[state.provider]);
    select.onchange = () => { state.model[state.provider] = Number(select.value); };
    footer.append(select);
  }
  footer.append(button('Re-imagine', reimagine, 'primary'));
  main.append(footer); root.append(main);
}
function render() {
  if (backgroundUrl) { URL.revokeObjectURL(backgroundUrl); backgroundUrl = null; }
  root.replaceChildren();
  if (state.book) reader(); else root.append(header(), library());
  if (state.error || state.notice) {
    const alert = element('div', state.error || state.notice, state.error ? 'alert error' : 'alert');
    alert.append(button('Dismiss', () => { state.error = ''; state.notice = ''; render(); }, 'secondary'));
    root.append(alert);
  }
  if (state.settings) {
    const dialog = settingsDialog(); root.append(dialog); dialog.showModal();
  }
  if (state.busy) {
    const overlay = element('div', null, 'loading-overlay');
    const box = element('div', null, 'loading-box');
    box.append(element('div', null, 'spinner'), element('h2', state.busy, 'busy-label'),
      element('p', 'Please wait while this finishes.', 'muted'));
    overlay.append(box); root.append(overlay);
    for (const child of root.children) if (child !== overlay) child.inert = true;
  }
}
document.addEventListener('keydown', event => {
  if (state.busy || state.settings || !state.book || /INPUT|SELECT|TEXTAREA/.test(event.target.tagName)) return;
  if (state.imageOnly && event.key === 'Escape') { state.imageOnly = false; render(); }
  else if (!state.imageOnly && event.key === 'ArrowLeft') { event.preventDefault(); goPage(state.book.page - 1); }
  else if (!state.imageOnly && event.key === 'ArrowRight') { event.preventDefault(); goPage(state.book.page + 1); }
});
async function start() {
  try {
    await refreshBooks();
    const last = await storage.last();
    if (last) state.book = await storage.book(last) ?? null;
    render();
  } catch (error) { report(error); }
}
start();
