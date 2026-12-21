// Small key-value storage in IndexedDB: for what is too big for `localStorage` (saved states, recent applications).
// All functions return `null` or `false` instead of throwing when storage is unavailable
// (private browsing, blocked storage): the interface does without.

const DB = "nwasabi";
const STORE = "kv";

function open(): Promise<IDBDatabase | null> {
  return new Promise((resolve) => {
    try {
      const request = indexedDB.open(DB, 1);
      request.onupgradeneeded = () => request.result.createObjectStore(STORE);
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => resolve(null);
      request.onblocked = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
}

async function run<T>(mode: IDBTransactionMode, task: (store: IDBObjectStore) => IDBRequest<T>): Promise<T | null> {
  const db = await open();
  if (!db) return null;
  return new Promise((resolve) => {
    try {
      const request = task(db.transaction(STORE, mode).objectStore(STORE));
      // The connection closes after each operation: they do not pile up and do not block a future version of the database.
      request.onsuccess = () => (db.close(), resolve(request.result));
      request.onerror = () => (db.close(), resolve(null));
    } catch {
      db.close();
      resolve(null);
    }
  });
}

export const idbGet = <T>(key: string): Promise<T | null> => run<T>("readonly", (s) => s.get(key) as IDBRequest<T>).then((v) => v ?? null);
export const idbSet = async (key: string, value: unknown): Promise<boolean> => (await run("readwrite", (s) => s.put(value, key))) !== null;
export const idbDelete = async (key: string): Promise<boolean> => (await run("readwrite", (s) => s.delete(key))) !== null;
