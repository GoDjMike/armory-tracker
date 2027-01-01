import { useEffect, useRef, useState } from "react";

interface UseBarcodeScannerOptions {
  enabled: boolean;
  onScan: (code: string) => void;
  minLength?: number;
  maxKeystrokeIntervalMs?: number;
}

/**
 * Global USB HID keyboard-wedge barcode & QR scanner hook.
 *
 * USB barcode scanners type characters rapidly (typically 5–30ms apart) followed
 * by Enter/Tab. This hook captures rapid sequences globally without breaking
 * normal human typing in form fields (when an input is focused, normal typing
 * is ignored; only bursts clearly faster than human typing or when no text
 * input is focused trigger a global scan).
 *
 * Cleans up all listeners and timers cleanly on unmount (zero memory leaks).
 */
export function useBarcodeScanner({
  enabled,
  onScan,
  minLength = 4,
  maxKeystrokeIntervalMs = 45,
}: UseBarcodeScannerOptions) {
  const [lastScannedAt, setLastScannedAt] = useState<number | null>(null);
  const bufferRef = useRef<string>("");
  const lastKeyTimeRef = useRef<number>(0);
  const fastKeyCountRef = useRef<number>(0);
  const resetTimerRef = useRef<number | null>(null);
  const onScanRef = useRef(onScan);
  onScanRef.current = onScan;

  useEffect(() => {
    if (!enabled) return;

    const clearBuffer = () => {
      bufferRef.current = "";
      fastKeyCountRef.current = 0;
      if (resetTimerRef.current !== null) {
        window.clearTimeout(resetTimerRef.current);
        resetTimerRef.current = null;
      }
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || e.metaKey) return;

      const target = e.target as HTMLElement | null;
      const isTextInput =
        target !== null &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      // If input explicitly opts into raw scanner capture, skip global hijack
      if (target?.dataset?.scannerInput === "true") {
        return;
      }

      const now = performance.now();
      const delta = now - lastKeyTimeRef.current;
      lastKeyTimeRef.current = now;

      if (e.key === "Enter" || e.key === "Tab") {
        const scanned = bufferRef.current.trim();
        const isFastBurst =
          scanned.length >= minLength && fastKeyCountRef.current >= minLength - 2;

        if (isFastBurst && (!isTextInput || fastKeyCountRef.current >= minLength - 1)) {
          e.preventDefault();
          e.stopPropagation();
          clearBuffer();
          setLastScannedAt(Date.now());
          onScanRef.current(scanned);
          return;
        }
        clearBuffer();
        return;
      }

      if (e.key.length === 1) {
        if (delta > maxKeystrokeIntervalMs * 2 && bufferRef.current.length > 0) {
          bufferRef.current = "";
          fastKeyCountRef.current = 0;
        }

        if (bufferRef.current.length > 0 && delta <= maxKeystrokeIntervalMs) {
          fastKeyCountRef.current += 1;
        }

        // Only accumulate while in a text input if strokes are scanner-fast
        if (!isTextInput || delta <= maxKeystrokeIntervalMs || bufferRef.current.length === 0) {
          bufferRef.current += e.key;
        }

        if (resetTimerRef.current !== null) {
          window.clearTimeout(resetTimerRef.current);
        }
        resetTimerRef.current = window.setTimeout(() => {
          bufferRef.current = "";
          fastKeyCountRef.current = 0;
          resetTimerRef.current = null;
        }, 180);
      }
    };

    window.addEventListener("keydown", handleKeyDown, true);
    return () => {
      window.removeEventListener("keydown", handleKeyDown, true);
      clearBuffer();
    };
  }, [enabled, minLength, maxKeystrokeIntervalMs]);

  return { lastScannedAt };
}
