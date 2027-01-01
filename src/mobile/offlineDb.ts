import type {
  JsonValue,
  MobileBootstrapResponse,
  MobileMutationKind,
  MobileSyncMutation,
  UserDto,
} from "../types/models";

const DB_NAME = "mo_armory_mobile_v1";
const DB_VERSION = 1;

export interface QueuedMutationRecord extends MobileSyncMutation {
  id?: number; // autoIncrement FIFO key
  status: "pending" | "syncing" | "failed";
  error: string | null;
  label: string;
}

export interface SyncLogRecord {
  id?: number;
  occurred_at: string;
  succeeded: number;
  deduplicated: number;
  failed: number;
  summary: string;
}

export interface MobileAuthCache {
  slug: string;
  device_token: string;
  e2e_key_b64: string | null;
  use_e2e: boolean;
  require_pin: boolean;
  pin_unlocked: boolean;
  wipe_cache_on_end: boolean;
  host_user_name: string | null;
  user: UserDto | null;
  saved_at: string;
}

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, DB_VERSION);
    req.onupgradeneeded = () => {
      const db = req.result;
      if (!db.objectStoreNames.contains("cache")) {
        db.createObjectStore("cache");
      }
      if (!db.objectStoreNames.contains("mutation_queue")) {
        const q = db.createObjectStore("mutation_queue", {
          keyPath: "id",
          autoIncrement: true,
        });
        q.createIndex("by_client_op_id", "client_op_id", { unique: true });
      }
      if (!db.objectStoreNames.contains("sync_log")) {
        db.createObjectStore("sync_log", {
          keyPath: "id",
          autoIncrement: true,
        });
      }
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error ?? new Error("IndexedDB open failed"));
  });
}

function txDone(tx: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error ?? new Error("IndexedDB transaction failed"));
    tx.onabort = () => reject(tx.error ?? new Error("IndexedDB transaction aborted"));
  });
}

export function getOrCreateDeviceIdentity(): { deviceId: string; deviceName: string } {
  let deviceId = "";
  let deviceName = "";
  try {
    deviceId = localStorage.getItem("mo_mobile_device_id") || "";
    if (!deviceId) {
      deviceId =
        typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
          ? crypto.randomUUID()
          : `mob-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
      localStorage.setItem("mo_mobile_device_id", deviceId);
    }
    deviceName = localStorage.getItem("mo_mobile_device_name") || "";
    if (!deviceName) {
      const ua = navigator.userAgent || "";
      if (/iPad/i.test(ua)) deviceName = "Armory iPad";
      else if (/iPhone/i.test(ua)) deviceName = "Armory iPhone";
      else if (/Android/i.test(ua)) deviceName = "Armory Android Tablet";
      else deviceName = "Mobile Companion";
      localStorage.setItem("mo_mobile_device_name", deviceName);
    }
  } catch {
    deviceId = "mobile-device";
    deviceName = "Armory Tablet";
  }
  return { deviceId, deviceName };
}

export function newMobileOpId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `op-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
}

// ============================================================================
// CACHE STORE (Auth + Bootstrap Snapshot)
// ============================================================================

export async function saveCacheValue<T>(key: string, value: T): Promise<void> {
  const db = await openDb();
  try {
    const tx = db.transaction("cache", "readwrite");
    tx.objectStore("cache").put(value, key);
    await txDone(tx);
  } finally {
    db.close();
  }
}

export async function loadCacheValue<T>(key: string): Promise<T | null> {
  const db = await openDb();
  try {
    return await new Promise<T | null>((resolve, reject) => {
      const tx = db.transaction("cache", "readonly");
      const req = tx.objectStore("cache").get(key);
      req.onsuccess = () => resolve((req.result as T | undefined) ?? null);
      req.onerror = () => reject(req.error);
    });
  } finally {
    db.close();
  }
}

export async function deleteCacheValue(key: string): Promise<void> {
  const db = await openDb();
  try {
    const tx = db.transaction("cache", "readwrite");
    tx.objectStore("cache").delete(key);
    await txDone(tx);
  } finally {
    db.close();
  }
}

export const saveAuthCache = (auth: MobileAuthCache) => saveCacheValue("auth", auth);
export const loadAuthCache = () => loadCacheValue<MobileAuthCache>("auth");
export const clearAuthCache = () => deleteCacheValue("auth");

export const saveBootstrapCache = (data: MobileBootstrapResponse) =>
  saveCacheValue("bootstrap", { ...data, cached_at: new Date().toISOString() });

export const loadBootstrapCache = () =>
  loadCacheValue<MobileBootstrapResponse & { cached_at?: string }>("bootstrap");

export const clearBootstrapCache = () => deleteCacheValue("bootstrap");

export async function getPendingQueueCount(): Promise<number> {
  const list = await listQueuedMutations();
  return list.length;
}

// ============================================================================
// FIFO MUTATION QUEUE
// ============================================================================

export async function enqueueMutation(params: {
  clientOpId?: string;
  kind: MobileMutationKind;
  label: string;
  payload: JsonValue;
}): Promise<QueuedMutationRecord> {
  const { deviceName } = getOrCreateDeviceIdentity();
  const record: QueuedMutationRecord = {
    client_op_id: params.clientOpId ?? newMobileOpId(),
    queued_at: new Date().toISOString(),
    device_name: deviceName,
    kind: params.kind,
    payload: params.payload,
    status: "pending",
    error: null,
    label: params.label,
  };

  const db = await openDb();
  try {
    const id = await new Promise<number>((resolve, reject) => {
      const tx = db.transaction("mutation_queue", "readwrite");
      const req = tx.objectStore("mutation_queue").add(record);
      req.onsuccess = () => resolve(req.result as number);
      req.onerror = () => reject(req.error);
    });
    return { ...record, id };
  } finally {
    db.close();
  }
}

export async function listQueuedMutations(): Promise<QueuedMutationRecord[]> {
  const db = await openDb();
  try {
    return await new Promise<QueuedMutationRecord[]>((resolve, reject) => {
      const tx = db.transaction("mutation_queue", "readonly");
      const req = tx.objectStore("mutation_queue").getAll();
      req.onsuccess = () => resolve((req.result as QueuedMutationRecord[]) ?? []);
      req.onerror = () => reject(req.error);
    });
  } finally {
    db.close();
  }
}

export async function updateQueuedMutation(rec: QueuedMutationRecord): Promise<void> {
  if (rec.id === undefined) return;
  const db = await openDb();
  try {
    const tx = db.transaction("mutation_queue", "readwrite");
    tx.objectStore("mutation_queue").put(rec);
    await txDone(tx);
  } finally {
    db.close();
  }
}

export async function removeQueuedMutation(id: number): Promise<void> {
  const db = await openDb();
  try {
    const tx = db.transaction("mutation_queue", "readwrite");
    tx.objectStore("mutation_queue").delete(id);
    await txDone(tx);
  } finally {
    db.close();
  }
}

// ============================================================================
// SYNC LOG (Capped to last 50 entries for zero memory/storage bloat)
// ============================================================================

export async function appendSyncLog(entry: Omit<SyncLogRecord, "id">): Promise<void> {
  const db = await openDb();
  try {
    const tx = db.transaction("sync_log", "readwrite");
    const store = tx.objectStore("sync_log");
    store.add(entry);
    await txDone(tx);

    const all = await listSyncLogs();
    if (all.length > 50) {
      const trimTx = db.transaction("sync_log", "readwrite");
      const trimStore = trimTx.objectStore("sync_log");
      const toRemove = all.slice(0, all.length - 50);
      for (const item of toRemove) {
        if (item.id !== undefined) trimStore.delete(item.id);
      }
      await txDone(trimTx);
    }
  } finally {
    db.close();
  }
}

export async function listSyncLogs(): Promise<SyncLogRecord[]> {
  const db = await openDb();
  try {
    return await new Promise<SyncLogRecord[]>((resolve, reject) => {
      const tx = db.transaction("sync_log", "readonly");
      const req = tx.objectStore("sync_log").getAll();
      req.onsuccess = () => resolve((req.result as SyncLogRecord[]) ?? []);
      req.onerror = () => reject(req.error);
    });
  } finally {
    db.close();
  }
}
