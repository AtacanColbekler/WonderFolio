import JSZip from 'jszip';
import { bookId, storage } from './storage.js';

export async function exportBackup() {
  const zip = new JSZip();
  const books = await storage.books();
  const manifest = { version: 1, last: await storage.last(), books: [] };
  for (const book of books) {
    const imagePages = Object.keys(book.images ?? {});
    manifest.books.push({ id: book.id, title: book.title, type: book.type,
      fileName: book.file.name ?? `book.${book.type}`, pages: book.pages, page: book.page, imagePages });
    zip.file(`books/${book.id}/original`, book.file);
    for (const page of imagePages) zip.file(`books/${book.id}/page-${page}.png`, book.images[page]);
  }
  zip.file('manifest.json', JSON.stringify(manifest));
  const blob = await zip.generateAsync({ type: 'blob' });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url; link.download = 'WonderFolio-backup.zip'; link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export async function importBackup(file) {
  const zip = await JSZip.loadAsync(file);
  const manifestEntry = zip.file('manifest.json');
  if (!manifestEntry) throw new Error('Backup manifest is missing.');
  const manifest = JSON.parse(await manifestEntry.async('string'));
  if (manifest.version !== 1 || !Array.isArray(manifest.books)) throw new Error('Unsupported backup format.');
  let added = 0;
  for (const entry of manifest.books) {
    if (!/^[a-f0-9]{64}$/.test(entry.id) || !['pdf', 'epub', 'txt'].includes(entry.type) ||
        typeof entry.title !== 'string' || !Array.isArray(entry.pages) ||
        !entry.pages.length || !entry.pages.every(page => typeof page === 'string') ||
        !Number.isInteger(entry.page) || entry.page < 0 || entry.page >= entry.pages.length) {
      throw new Error('Invalid book in backup.');
    }
    if (await storage.book(entry.id)) continue;
    const original = zip.file(`books/${entry.id}/original`);
    if (!original) throw new Error('A book file is missing from the backup.');
    const blob = await original.async('blob');
    const bookFile = new File([blob], `book.${entry.type}`);
    if (await bookId(bookFile) !== entry.id) throw new Error('A book in the backup failed verification.');
    const images = {};
    for (const page of entry.imagePages ?? []) {
      if (!/^\d+$/.test(page) || Number(page) >= entry.pages.length) throw new Error('Invalid image page.');
      const image = zip.file(`books/${entry.id}/page-${page}.png`);
      if (!image) throw new Error('An illustration is missing from the backup.');
      images[page] = new Blob([await image.async('arraybuffer')], { type: 'image/png' });
    }
    await storage.save({ id: entry.id, title: entry.title, type: entry.type,
      file: bookFile, pages: entry.pages, page: entry.page, images });
    added++;
  }
  return added;
}
