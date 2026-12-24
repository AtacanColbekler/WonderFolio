// Books, progress and illustrations stay in this browser's IndexedDB.
const database = new Promise((resolve, reject) => {
  const request = indexedDB.open('wonderfolio', 1);
  request.onupgradeneeded = () => {
    request.result.createObjectStore('books', { keyPath: 'id' });
    request.result.createObjectStore('settings');
  };
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(request.error);
});

async function operation(store, mode, action) {
  const db = await database;
  return new Promise((resolve, reject) => {
    const transaction = db.transaction(store, mode);
    const request = action(transaction.objectStore(store));
    let result;
    request.onsuccess = () => { result = request.result; };
    transaction.oncomplete = () => resolve(result);
    transaction.onerror = () => reject(transaction.error);
    transaction.onabort = () => reject(transaction.error ?? new Error('Storage transaction aborted'));
  });
}

export const storage = {
  books: () => operation('books', 'readonly', store => store.getAll()),
  book: id => operation('books', 'readonly', store => store.get(id)),
  save: book => operation('books', 'readwrite', store => store.put(book)),
  last: () => operation('settings', 'readonly', store => store.get('last')),
  setLast: id => operation('settings', 'readwrite', store => store.put(id, 'last')),
};

export async function bookId(file) {
  const hash = await crypto.subtle.digest('SHA-256', await file.arrayBuffer());
  return Array.from(new Uint8Array(hash), byte => byte.toString(16).padStart(2, '0')).join('');
}
