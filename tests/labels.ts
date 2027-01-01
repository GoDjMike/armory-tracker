import jsQR from "jsqr";
import { readFrame, readPhoto } from "../src/mobile/decodeBarcode";

declare const LABELS: { code: string; label: string; link: string; qr: string };

async function raster(svg: string, rotate = false) {
  const image = new Image();
  image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
  await image.decode();
  const canvas = document.createElement("canvas");
  const scale = image.width < 300 ? 1.3 : 1;
  canvas.width = Math.round((rotate ? image.height : image.width) * scale);
  canvas.height = Math.round((rotate ? image.width : image.height) * scale);
  const ctx = canvas.getContext("2d")!;
  if (rotate) {
    ctx.translate(canvas.width, 0);
    ctx.rotate(Math.PI / 2);
  }
  ctx.scale(scale, scale);
  ctx.drawImage(image, 0, 0);
  return canvas;
}

async function test() {
  const qr = await raster(LABELS.qr);
  const pixels = qr.getContext("2d")!.getImageData(0, 0, qr.width, qr.height);
  if (jsQR(pixels.data, qr.width, qr.height)?.data !== LABELS.link) throw Error("QR did not match");
  // Use the same video element and frame path as a tablet without the native
  // BarcodeDetector. A canvas stream avoids touching a real camera.
  for (const [canvas, expected] of [[qr, LABELS.link], [await raster(LABELS.label), LABELS.code]] as const) {
    const video = document.createElement("video");
    video.muted = true;
    const stream = canvas.captureStream(10);
    video.srcObject = stream;
    const redraw = setInterval(() => canvas.getContext("2d")!.fillRect(0, 0, 1, 1), 80);
    try {
      await video.play();
      if (readFrame(video) !== expected) throw Error("Live frame did not match");
    } finally {
      clearInterval(redraw);
      stream.getTracks().forEach(track => track.stop());
      video.srcObject = null;
    }
  }
  for (const rotate of [false, true]) {
    const canvas = await raster(LABELS.label, rotate);
    const blob = await new Promise<Blob>(resolve => canvas.toBlob(b => resolve(b!), "image/jpeg", 0.85));
    const text = await readPhoto(new File([blob], "tag.jpg", { type: "image/jpeg" }));
    if (text !== LABELS.code) throw Error("Wrong barcode, rotated=" + rotate);
  }
  return "PASS";
}
test().catch(String).then(body => fetch(location.pathname + "/result", { method: "POST", body }));
