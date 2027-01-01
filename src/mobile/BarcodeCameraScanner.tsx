import React, { useEffect, useRef, useState } from "react";
import { Camera, CameraOff, ScanBarcode, Search } from "lucide-react";

interface BarcodeCameraScannerProps {
  onDetect: (code: string) => void;
  placeholder?: string;
  buttonLabel?: string;
  autoCloseOnDetect?: boolean;
}

interface BarcodeDetectorLike {
  detect: (source: ImageBitmapSource) => Promise<Array<{ rawValue: string }>>;
}

declare global {
  interface Window {
    BarcodeDetector?: new (opts?: { formats?: string[] }) => BarcodeDetectorLike;
  }
}

export const BarcodeCameraScanner: React.FC<BarcodeCameraScannerProps> = ({
  onDetect,
  placeholder = "Scan or type Tag #, Barcode, or Serial #...",
  buttonLabel = "Look Up",
  autoCloseOnDetect = true,
}) => {
  const [cameraOpen, setCameraOpen] = useState(false);
  const [cameraError, setCameraError] = useState<string | null>(null);
  const [reading, setReading] = useState(false);
  const photoRef = useRef<HTMLInputElement>(null);
  const canStream = window.isSecureContext && Boolean(navigator.mediaDevices?.getUserMedia);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  const scanPhoto = async (file: File) => {
    setReading(true);
    setCameraError(null);
    try {
      const { readPhoto } = await import("./decodeBarcode");
      const text = await readPhoto(file);
      if (!mounted.current) return;
      if (text) onDetectRef.current(text);
      else setCameraError("No barcode found. Fill the photo with one label, keep both ends visible and avoid glare.");
    } catch {
      if (mounted.current) setCameraError("Couldn’t read this photo. Try another photo or type the code.");
    } finally {
      if (mounted.current) setReading(false);
    }
  };
  const [manualCode, setManualCode] = useState("");

  const videoRef = useRef<HTMLVideoElement>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const rafRef = useRef<number | null>(null);
  const lastCodeRef = useRef<{ code: string; at: number }>({ code: "", at: 0 });
  const onDetectRef = useRef(onDetect);
  onDetectRef.current = onDetect;

  const stopCamera = () => {
    if (rafRef.current !== null) {
      window.cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
    if (streamRef.current) {
      streamRef.current.getTracks().forEach((t) => t.stop());
      streamRef.current = null;
    }
    if (videoRef.current) {
      videoRef.current.srcObject = null;
    }
  };

  useEffect(() => {
    if (!cameraOpen) {
      stopCamera();
      return;
    }

    let cancelled = false;
    setCameraError(null);

    const start = async () => {
      if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
        setCameraError(
          "Camera access requires HTTPS or localhost on this browser. Use the manual/Bluetooth scan box below."
        );
        return;
      }

      try {
        const stream = await navigator.mediaDevices.getUserMedia({
          video: { facingMode: { ideal: "environment" }, width: { ideal: 1920 }, height: { ideal: 1080 } },
          audio: false,
        });
        if (cancelled) {
          stream.getTracks().forEach((t) => t.stop());
          return;
        }
        streamRef.current = stream;
        if (videoRef.current) {
          videoRef.current.srcObject = stream;
          await videoRef.current.play();
        }

        if (cancelled) return;
        let detector: BarcodeDetectorLike | undefined;
        try {
          if (window.BarcodeDetector) detector = new window.BarcodeDetector();
        } catch { /* Use the bundled decoder below. */ }
        const { readFrame } = await import("./decodeBarcode");
        if (cancelled) return;
        let lastScan = 0;
        const scanLoop = async (ts: number) => {
          if (cancelled) return;
          const video = videoRef.current;
          if (ts - lastScan > 300 && video && video.readyState >= 2) {
            lastScan = ts;
            let value = "";
            if (detector) {
              try { value = (await detector.detect(video))[0]?.rawValue?.trim() || ""; }
              catch { detector = undefined; }
            }
            if (cancelled) return;
            if (!value) {
              try { value = readFrame(video); } catch { /* partial video frame */ }
            }
            const now = Date.now();
            if (value && (value !== lastCodeRef.current.code || now - lastCodeRef.current.at > 2000)) {
              lastCodeRef.current = { code: value, at: now };
              onDetectRef.current(value);
              if (autoCloseOnDetect) {
                setCameraOpen(false);
                return;
              }
            }
          }
          if (!cancelled) rafRef.current = window.requestAnimationFrame(scanLoop);
        };
        rafRef.current = window.requestAnimationFrame(scanLoop);
      } catch (err) {
        if (!cancelled) {
          stopCamera();
          setCameraOpen(false);
          setCameraError("Live camera unavailable. Check camera permission, take a barcode photo or type the code.");
        }
      }
    };

    void start();
    return () => {
      cancelled = true;
      stopCamera();
    };
  }, [cameraOpen, autoCloseOnDetect]);

  const handleManualSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const code = manualCode.trim();
    if (!code) return;
    onDetect(code);
    setManualCode("");
  };

  return (
    <div className="space-y-2.5">
      <form onSubmit={handleManualSubmit} className="flex gap-2">
        <div className="relative flex-1">
          <ScanBarcode className="pointer-events-none absolute left-3 top-1/2 h-5 w-5 -translate-y-1/2 text-slate-400" />
          <input
            type="text"
            autoCapitalize="characters"
            autoCorrect="off"
            className="input-field py-3 pl-10 font-mono text-sm"
            placeholder={placeholder}
            value={manualCode}
            onChange={(e) => setManualCode(e.target.value)}
          />
        </div>
        {canStream && <button
          type="button"
          disabled={reading}
          onClick={() => setCameraOpen((o) => !o)}
          className={`inline-flex items-center justify-center gap-1.5 rounded-lg px-3.5 py-2.5 text-sm font-bold shadow-sm transition ${
            cameraOpen
              ? "bg-red-700 text-white"
              : "bg-accent-fill text-accent-ink active:bg-accent-hover"
          }`}
          aria-label={cameraOpen ? "Stop camera scanner" : "Open camera scanner"}
        >
          {cameraOpen ? <CameraOff className="h-5 w-5" /> : <Camera className="h-5 w-5" />}
          <span className="hidden sm:inline">{cameraOpen ? "Stop" : "Camera"}</span>
        </button>}
        <button type="submit" disabled={!manualCode.trim()} className="btn-primary px-4">
          <Search className="h-4 w-4" />
          <span className="hidden sm:inline">{buttonLabel}</span>
        </button>
      </form>

      {!cameraOpen && (
        <>
          <input ref={photoRef} type="file" accept="image/*" capture="environment" className="hidden"
            aria-label="Barcode photo" onChange={e => {
              const file = e.target.files?.[0];
              e.target.value = "";
              if (file) void scanPhoto(file);
            }} />
          <button type="button" className="btn-secondary w-full py-3" disabled={reading}
            onClick={() => photoRef.current?.click()}>
            <Camera className="h-5 w-5" /> {reading ? "Reading barcode…" : "Take barcode photo"}
          </button>
          {!canStream && <p className="text-xs text-slate-600">Photos are read on this device. Live scanning needs HTTPS and camera permission.</p>}
          {cameraError && <p role="alert" className="text-sm text-amber-900">{cameraError}</p>}
        </>
      )}
      {cameraOpen && (
        <div className="overflow-hidden rounded-xl border-2 border-accent-bar bg-surface-sidebar">
          {cameraError ? (
            <div className="p-4 text-xs text-amber-200">{cameraError}</div>
          ) : (
            <div className="relative">
              <video
                ref={videoRef}
                playsInline
                muted
                className="h-56 w-full object-cover"
              />
              {/* Aiming reticle overlay */}
              <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                <div className="h-32 w-64 rounded-xl border-2 border-accent-soft-border shadow-[0_0_0_9999px_rgba(0,0,0,0.35)]" />
              </div>
              <div className="bg-surface-sidebar px-3 py-2 text-center text-[11px] font-semibold text-slate-200">
                Center one barcode or QR code in the frame.
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
};
