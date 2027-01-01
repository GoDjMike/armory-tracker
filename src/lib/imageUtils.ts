export interface CompressedPhotoResult {
  fileName: string;
  mimeType: string;
  dataBase64: string;
  previewDataUrl: string;
  byteSize: number;
}

/**
 * Resizes and compresses an uploaded or camera-captured image using an offscreen canvas
 * (max 1600px on the longest edge, JPEG quality 0.82) to keep SQLite/LAN transfers fast
 * and avoid keeping huge raw camera bitmaps in memory.
 */
export async function compressImageFile(
  file: File,
  maxDimension = 1600,
  quality = 0.82
): Promise<CompressedPhotoResult> {
  const objectUrl = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error("Could not decode image file."));
      el.src = objectUrl;
    });

    let width = img.naturalWidth || img.width;
    let height = img.naturalHeight || img.height;
    if (width > maxDimension || height > maxDimension) {
      if (width >= height) {
        height = Math.round((height * maxDimension) / width);
        width = maxDimension;
      } else {
        width = Math.round((width * maxDimension) / height);
        height = maxDimension;
      }
    }

    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, width);
    canvas.height = Math.max(1, height);
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Canvas 2D context unavailable.");
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);

    const mimeType = "image/jpeg";
    const dataUrl = canvas.toDataURL(mimeType, quality);
    const base64 = dataUrl.includes(",") ? dataUrl.split(",")[1] : dataUrl;
    const approxBytes = Math.round((base64.length * 3) / 4);
    const baseName = file.name ? file.name.replace(/\.[^.]+$/, "") : `photo-${Date.now()}`;

    // Release canvas bitmap memory promptly
    canvas.width = 0;
    canvas.height = 0;

    return {
      fileName: `${baseName}.jpg`,
      mimeType,
      dataBase64: base64,
      previewDataUrl: dataUrl,
      byteSize: approxBytes,
    };
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}

export const PHOTO_TYPE_OPTIONS: { value: string; label: string }[] = [
  { value: "general", label: "General View" },
  { value: "serial_number", label: "Serial Number Close-Up" },
  { value: "damage", label: "Damage / Malfunction" },
  { value: "repair", label: "Armorer Repair / Upgrade" },
  { value: "custody", label: "Custody Sign-Out / Return" },
  { value: "audit", label: "Vault Audit Proof" },
];

export function formatPhotoType(t: string): string {
  return PHOTO_TYPE_OPTIONS.find((o) => o.value === t)?.label ?? t;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}
