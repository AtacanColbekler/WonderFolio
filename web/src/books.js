import * as pdfjs from 'pdfjs-dist';
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import JSZip from 'jszip';

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

function textPages(text) {
  return text.replace(/^\uFEFF/, '').split('\f').flatMap(section => {
    const pages = [];
    let chunk = '';
    for (const word of section.match(/\S+\s*/gu) ?? []) {
      if (chunk.length + word.length > 2400 && chunk) { pages.push(chunk.trim()); chunk = ''; }
      chunk += word;
    }
    pages.push(chunk.trim());
    return pages;
  });
}

function parseXml(source) {
  const xml = new DOMParser().parseFromString(source, 'application/xml');
  if (xml.querySelector('parsererror')) throw new Error('Invalid EPUB document');
  return xml;
}

function resolveZipPath(base, relative) {
  const parts = base.split('/').filter(Boolean);
  for (const part of decodeURIComponent(relative.split('#')[0]).split('/')) {
    if (part === '..') { if (!parts.length) throw new Error('Invalid EPUB path'); parts.pop(); }
    else if (part && part !== '.') parts.push(part);
  }
  return parts.join('/');
}

async function epubPages(file) {
  const zip = await JSZip.loadAsync(file);
  const read = async path => {
    const entry = zip.file(path);
    if (!entry) throw new Error('Missing EPUB entry');
    return entry.async('string');
  };
  const container = parseXml(await read('META-INF/container.xml'));
  const packagePath = container.getElementsByTagName('rootfile')[0]?.getAttribute('full-path');
  if (!packagePath) throw new Error('EPUB package not found');
  const opf = parseXml(await read(packagePath));
  const elements = [...opf.getElementsByTagName('*')];
  const manifest = new Map(elements.filter(e => e.localName === 'item')
    .map(e => [e.getAttribute('id'), e.getAttribute('href')]));
  const spine = elements.filter(e => e.localName === 'itemref');
  const base = packagePath.split('/').slice(0, -1).join('/');
  const pages = [];
  for (const item of spine) {
    const href = manifest.get(item.getAttribute('idref'));
    if (!href) continue;
    const html = new DOMParser().parseFromString(await read(resolveZipPath(base, href)), 'text/html');
    html.querySelectorAll('script,style,nav').forEach(node => node.remove());
    html.querySelectorAll('p,div,li,h1,h2,h3,br,blockquote').forEach(node => node.append('\n\n'));
    pages.push(html.body.textContent.trim());
  }
  return pages;
}

export async function extractPages(file, onProgress = () => {}) {
  const type = file.name.split('.').pop().toLowerCase();
  let pages;
  if (type === 'pdf') {
    const task = pdfjs.getDocument({ data: await file.arrayBuffer() });
    try {
      const pdf = await task.promise;
      pages = [];
      for (let number = 1; number <= pdf.numPages; number++) {
        const page = await pdf.getPage(number);
        const content = await page.getTextContent();
        pages.push(content.items.map(item => 'str' in item ? item.str + (item.hasEOL ? '\n' : ' ') : '').join('').trim());
        onProgress(number, pdf.numPages);
      }
    } finally { await task.destroy(); }
  } else if (type === 'epub') pages = await epubPages(file);
  else if (type === 'txt') pages = textPages(await file.text());
  else throw new Error('Choose a PDF, EPUB or TXT file.');
  if (!pages.length) throw new Error('No pages found in this book.');
  return { type, pages };
}
