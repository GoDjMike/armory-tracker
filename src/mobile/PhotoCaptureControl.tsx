import React, { useRef, useState } from "react";
import { Camera, CheckCircle2, Loader2, X } from "lucide-react";
import {
  compressImageFile,
  formatBytes,
  PHOTO_TYPE_OPTIONS,
  type CompressedPhotoResult,
} from "../lib/imageUtils";

interface PhotoCaptureControlProps {
  onCaptured: (data: {
    fileName: string;
    mimeType: string;
    dataBase64: string;
    photoType: string;
    caption: string;
  }) => Promise<void> | void;
  defaultPhotoType?: string;
  submitLabel?: string;
  compact?: boolean;
}

export const PhotoCaptureControl: React.FC<PhotoCaptureControlProps> = ({
  onCaptured,
  defaultPhotoType = "general",
  submitLabel = "Save / Queue Photo",
  compact = false,
}) => {
  const inputRef = useRef<HTMLInputElement>(null);
  const [photoType, setPhotoType] = useState(defaultPhotoType);
  const [caption, setCaption] = useState("");
  const [preview, setPreview] = useState<CompressedPhotoResult | null>(null);
  const [processing, setProcessing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    setProcessing(true);
    setError(null);
    try {
      const compressed = await compressImageFile(file, 1600, 0.82);
      setPreview(compressed);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not process photo.");
    } finally {
      setProcessing(false);
      if (inputRef.current) inputRef.current.value = "";
    }
  };

  const handleSave = async () => {
    if (!preview) return;
    setSaving(true);
    setError(null);
    try {
      await onCaptured({
        fileName: preview.fileName,
        mimeType: preview.mimeType,
        dataBase64: preview.dataBase64,
        photoType,
        caption: caption.trim(),
      });
      setPreview(null);
      setCaption("");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save photo.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className={`space-y-3 rounded-xl border border-slate-200 bg-slate-50 ${compact ? "p-3" : "p-4"}`}>
      <input
        ref={inputRef}
        type="file"
        accept="image/*"
        capture="environment"
        className="hidden"
        onChange={handleFileChange}
      />

      {error && (
        <div className="rounded-lg border border-red-300 bg-red-50 p-2.5 text-xs font-semibold text-red-800">
          {error}
        </div>
      )}

      {!preview ? (
        <button
          type="button"
          disabled={processing}
          onClick={() => inputRef.current?.click()}
          className="btn-gold w-full py-3.5 text-sm font-extrabold"
        >
          {processing ? (
            <Loader2 className="h-5 w-5 animate-spin" />
          ) : (
            <Camera className="h-5 w-5" />
          )}
          {processing ? "Compressing Photo..." : "Snap Photo with Camera"}
        </button>
      ) : (
        <div className="space-y-3">
          <div className="relative overflow-hidden rounded-lg border border-slate-200 bg-white">
            <img
              src={preview.previewDataUrl}
              alt="Captured preview"
              className="max-h-56 w-full object-contain"
            />
            <button
              type="button"
              onClick={() => setPreview(null)}
              className="absolute right-2 top-2 rounded-full bg-black/70 p-1.5 text-white"
              aria-label="Discard photo"
            >
              <X className="h-4 w-4" />
            </button>
            <div className="bg-surface-sidebar/90 px-2.5 py-1 text-right font-mono text-[10px] text-white">
              Compressed JPEG • {formatBytes(preview.byteSize)}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <div>
              <label className="field-label">Photo Type</label>
              <select
                className="input-field py-2.5 text-sm"
                value={photoType}
                onChange={(e) => setPhotoType(e.target.value)}
              >
                {PHOTO_TYPE_OPTIONS.map((o) => (
                  <option key={o.value} value={o.value}>
                    {o.label}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="field-label">Caption / Note</label>
              <input
                type="text"
                className="input-field py-2.5 text-sm"
                placeholder="Optional note..."
                value={caption}
                onChange={(e) => setCaption(e.target.value)}
              />
            </div>
          </div>

          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => inputRef.current?.click()}
              className="btn-secondary flex-1 py-3"
            >
              Retake
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={handleSave}
              className="btn-primary flex-1 py-3"
            >
              {saving ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <CheckCircle2 className="h-4 w-4" />
              )}
              {saving ? "Saving..." : submitLabel}
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
