import { BarcodeFormat, BinaryBitmap, DecodeHintType, HybridBinarizer, MultiFormatReader, RGBLuminanceSource } from "@zxing/library";

const formats = [
  BarcodeFormat.CODE_128, BarcodeFormat.CODE_39, BarcodeFormat.QR_CODE,
  BarcodeFormat.DATA_MATRIX, BarcodeFormat.EAN_8, BarcodeFormat.EAN_13,
  BarcodeFormat.UPC_A, BarcodeFormat.UPC_E, BarcodeFormat.ITF,
];

// Bound the canvas even for high-resolution phone photos. Nothing leaves the
// device except the resulting text passed to the existing lookup or audit flow.
export function readFrame(source: HTMLVideoElement | HTMLImageElement, still = false): string {
  const video = source instanceof HTMLVideoElement;
  const w = video ? source.videoWidth : source.naturalWidth;
  const h = video ? source.videoHeight : source.naturalHeight;
  if (!w || !h) return "";
  const scale = Math.min(1, (still ? 2048 : 1024) / Math.max(w, h));
  const width = Math.max(1, Math.round(w * scale));
  const height = Math.max(1, Math.round(h * scale));
  const canvas = document.createElement("canvas");
  const reader = new MultiFormatReader();
  const hints = new Map<DecodeHintType, unknown>([[DecodeHintType.POSSIBLE_FORMATS, formats]]);
  if (still) hints.set(DecodeHintType.TRY_HARDER, true);
  reader.setHints(hints);
  try {
    for (const rotate of still ? [false, true] : [false]) {
      canvas.width = rotate ? height : width;
      canvas.height = rotate ? width : height;
      const ctx = canvas.getContext("2d", { willReadFrequently: true });
      if (!ctx) throw new Error("Image processing is unavailable.");
      if (rotate) {
        ctx.translate(height, 0);
        ctx.rotate(Math.PI / 2);
      }
      ctx.drawImage(source, 0, 0, width, height);
      const image = ctx.getImageData(0, 0, canvas.width, canvas.height);
      const luminance = new RGBLuminanceSource(new Int32Array(image.data.buffer), canvas.width, canvas.height);
      try {
        return reader.decodeWithState(new BinaryBitmap(new HybridBinarizer(luminance))).getText().trim();
      } catch {
        // A vertical label may be readable in the other orientation.
      }
    }
    return "";
  } finally {
    reader.reset();
    canvas.width = canvas.height = 0;
  }
}

export async function readPhoto(file: File): Promise<string> {
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    return readFrame(image, true);
  } finally {
    URL.revokeObjectURL(url);
  }
}
