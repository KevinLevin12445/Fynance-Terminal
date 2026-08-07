/**
 * AK-TERMINAL — Offline Persistence & Sync Service (IndexedDB)
 * Secondary offline persistence layer for local caching and offline sync queue.
 *
 * Rules:
 *   1. Primary source of truth is PostgreSQL when online.
 *   2. Server data with newer timestamps always takes precedence.
 *   3. Offline edits enter the sync_queue and flush automatically on reconnect.
 */

const DB_NAME = "AK_TERMINAL_DB";
const DB_VERSION = 1;

export interface JournalNoteLocal {
  id: string;
  symbol?: string;
  tags: string[];
  note: string;
  updated_at: string;
  sync_status: "synced" | "pending_sync";
}

export interface SyncQueueItem {
  id: string;
  action: "SAVE_NOTE" | "DELETE_NOTE" | "SAVE_WATCHLIST";
  payload: Record<string, unknown>;
  timestamp: string;
  retries: number;
}

function openDB(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    if (typeof indexedDB === "undefined") {
      reject(new Error("IndexedDB not available in this environment."));
      return;
    }
    const request = indexedDB.open(DB_NAME, DB_VERSION);

    request.onupgradeneeded = (e) => {
      const db = (e.target as IDBOpenDBRequest).result;
      if (!db.objectStoreNames.contains("journal_notes")) {
        const notesStore = db.createObjectStore("journal_notes", { keyPath: "id" });
        notesStore.createIndex("updated_at", "updated_at", { unique: false });
        notesStore.createIndex("sync_status", "sync_status", { unique: false });
      }
      if (!db.objectStoreNames.contains("watchlists")) {
        db.createObjectStore("watchlists", { keyPath: "id" });
      }
      if (!db.objectStoreNames.contains("sync_queue")) {
        const queueStore = db.createObjectStore("sync_queue", { keyPath: "id" });
        queueStore.createIndex("timestamp", "timestamp", { unique: false });
      }
    };

    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

// ── Journal Notes Operations ──────────────────────────────────────────────────

export async function saveJournalNoteLocal(note: JournalNoteLocal): Promise<void> {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("journal_notes", "readwrite");
    const store = tx.objectStore("journal_notes");
    store.put(note);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}

export async function getJournalNotesLocal(): Promise<JournalNoteLocal[]> {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("journal_notes", "readonly");
    const store = tx.objectStore("journal_notes");
    const req = store.getAll();
    req.onsuccess = () => resolve(req.result as JournalNoteLocal[]);
    req.onerror = () => reject(req.error);
  });
}

// ── Sync Queue Operations ─────────────────────────────────────────────────────

export async function enqueueSyncItem(item: SyncQueueItem): Promise<void> {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("sync_queue", "readwrite");
    const store = tx.objectStore("sync_queue");
    store.put(item);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}

export async function getPendingSyncItems(): Promise<SyncQueueItem[]> {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("sync_queue", "readonly");
    const store = tx.objectStore("sync_queue");
    const req = store.getAll();
    req.onsuccess = () => resolve(req.result as SyncQueueItem[]);
    req.onerror = () => reject(req.error);
  });
}

export async function removeSyncItem(id: string): Promise<void> {
  const db = await openDB();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("sync_queue", "readwrite");
    const store = tx.objectStore("sync_queue");
    store.delete(id);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}

/**
 * Flushes pending offline sync operations to PostgreSQL when network recovers.
 */
export async function flushOfflineSyncQueue(
  apiCaller: (path: string, body: Record<string, unknown>) => Promise<unknown>
): Promise<{ flushed: number; remaining: number }> {
  const items = await getPendingSyncItems();
  let flushed = 0;

  for (const item of items) {
    try {
      if (item.action === "SAVE_NOTE") {
        await apiCaller("/api/v1/journal/notes", item.payload);
      }
      await removeSyncItem(item.id);
      flushed++;
    } catch {
      item.retries += 1;
      await enqueueSyncItem(item);
    }
  }

  const remaining = (await getPendingSyncItems()).length;
  return { flushed, remaining };
}
