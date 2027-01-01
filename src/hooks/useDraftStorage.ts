import { useCallback, useEffect, useState } from "react";

/**
 * Postel's Law draft preservation hook.
 * Automatically persists in-progress form entries to sessionStorage so accidental
 * Escape presses, backdrop clicks, or transient errors never discard user work.
 */
export function useDraftStorage<T>(storageKey: string, enabled: boolean) {
  const [hasDraft, setHasDraft] = useState(false);
  const [savedAt, setSavedAt] = useState<string | null>(null);

  const readDraft = useCallback((): T | null => {
    if (typeof window === "undefined") return null;
    try {
      const raw = window.sessionStorage.getItem(storageKey);
      if (!raw) return null;
      const parsed = JSON.parse(raw) as { data: T; savedAt: string };
      return parsed?.data ?? null;
    } catch {
      return null;
    }
  }, [storageKey]);

  useEffect(() => {
    if (!enabled || typeof window === "undefined") return;
    try {
      const raw = window.sessionStorage.getItem(storageKey);
      if (raw) {
        const parsed = JSON.parse(raw) as { savedAt?: string };
        setHasDraft(true);
        setSavedAt(parsed?.savedAt ?? null);
      } else {
        setHasDraft(false);
        setSavedAt(null);
      }
    } catch {
      setHasDraft(false);
    }
  }, [storageKey, enabled]);

  const saveDraft = useCallback(
    (data: T) => {
      if (!enabled || typeof window === "undefined") return;
      try {
        const stamp = new Date().toLocaleTimeString([], {
          hour: "2-digit",
          minute: "2-digit",
        });
        window.sessionStorage.setItem(
          storageKey,
          JSON.stringify({ data, savedAt: stamp })
        );
        setHasDraft(true);
        setSavedAt(stamp);
      } catch {
        // Ignore storage quota errors cleanly
      }
    },
    [storageKey, enabled]
  );

  const clearDraft = useCallback(() => {
    if (typeof window === "undefined") return;
    try {
      window.sessionStorage.removeItem(storageKey);
    } catch {
      // ignore
    }
    setHasDraft(false);
    setSavedAt(null);
  }, [storageKey]);

  return { hasDraft, savedAt, readDraft, saveDraft, clearDraft };
}
