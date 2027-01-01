import type { MobileE2eEnvelope } from "../types/models";

export interface ParsedSessionLaunch {
  slug: string | null;
  pairingToken: string | null;
  e2eKeyB64: string | null;
  cryptoSupported: boolean;
}

/**
 * Extracts `/s/<slug>/...`, `?pair=<token>`, and `#k=<base64url>` on initial load,
 * then IMMEDIATELY strips `?pair=...#k=...` from the browser address bar so the
 * single-use pairing nonce and AES-256-GCM key never linger in history or screenshots.
 */
export function parseAndStripSessionLaunchUrl(): ParsedSessionLaunch {
  const pathname = window.location.pathname || "";
  const slugMatch = pathname.match(/\/s\/([^/]+)/);
  const slug = slugMatch ? decodeURIComponent(slugMatch[1]) : null;

  const params = new URLSearchParams(window.location.search || "");
  const pairingToken = params.get("pair");

  const hash = (window.location.hash || "").replace(/^#/, "");
  const hashParams = new URLSearchParams(hash);
  const e2eKeyB64 = hashParams.get("k");

  // Immediately strip sensitive pairing token & E2E key fragment from the URL bar
  if (pairingToken || e2eKeyB64 || window.location.search || window.location.hash) {
    try {
      window.history.replaceState(null, "", pathname);
    } catch {
      // Ignore if restricted
    }
  }

  return {
    slug,
    pairingToken,
    e2eKeyB64,
    cryptoSupported: isWebCryptoAvailable(),
  };
}

export function isWebCryptoAvailable(): boolean {
  return (
    typeof window !== "undefined" &&
    Boolean(window.isSecureContext) &&
    Boolean(window.crypto && window.crypto.subtle)
  );
}

function base64ToBytes(b64: string): Uint8Array {
  const normalized = b64.replace(/-/g, "+").replace(/_/g, "/");
  const pad = normalized.length % 4 === 0 ? "" : "=".repeat(4 - (normalized.length % 4));
  const binary = window.atob(normalized + pad);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, i + chunkSize);
    binary += String.fromCharCode(...slice);
  }
  return window.btoa(binary);
}

async function importAesKey(keyB64: string): Promise<CryptoKey> {
  const raw = base64ToBytes(keyB64);
  if (raw.byteLength !== 32) {
    throw new Error(`Invalid AES-256 key length (${raw.byteLength} bytes, expected 32).`);
  }
  return window.crypto.subtle.importKey(
    "raw",
    raw.buffer as ArrayBuffer,
    { name: "AES-GCM", length: 256 },
    false,
    ["encrypt", "decrypt"]
  );
}

/**
 * Encrypts a JSON payload using AES-256-GCM with a random 12-byte IV and AAD = slug.
 * Zero-knowledge reverse proxy relays only ever see `{ iv_b64, ciphertext_b64 }`.
 */
export async function encryptEnvelope(
  keyB64: string,
  slug: string,
  payload: unknown
): Promise<MobileE2eEnvelope> {
  if (!isWebCryptoAvailable()) {
    throw new Error("WebCrypto AES-GCM requires a secure HTTPS/localhost context.");
  }
  const key = await importAesKey(keyB64);
  const iv = window.crypto.getRandomValues(new Uint8Array(12));
  const encoded = new TextEncoder().encode(JSON.stringify(payload));
  const aad = new TextEncoder().encode(slug);

  const cipherBuf = await window.crypto.subtle.encrypt(
    {
      name: "AES-GCM",
      iv: iv.buffer as ArrayBuffer,
      additionalData: aad.buffer as ArrayBuffer,
    },
    key,
    encoded.buffer as ArrayBuffer
  );

  return {
    iv_b64: bytesToBase64(iv),
    ciphertext_b64: bytesToBase64(new Uint8Array(cipherBuf)),
  };
}

/**
 * Decrypts a server `{ iv_b64, ciphertext_b64 }` envelope using AES-256-GCM (AAD = slug).
 */
export async function decryptEnvelope<T = unknown>(
  keyB64: string,
  slug: string,
  envelope: MobileE2eEnvelope
): Promise<T> {
  if (!isWebCryptoAvailable()) {
    throw new Error("WebCrypto AES-GCM unavailable.");
  }
  const key = await importAesKey(keyB64);
  const iv = base64ToBytes(envelope.iv_b64);
  const cipher = base64ToBytes(envelope.ciphertext_b64);
  const aad = new TextEncoder().encode(slug);

  const plainBuf = await window.crypto.subtle.decrypt(
    {
      name: "AES-GCM",
      iv: iv.buffer as ArrayBuffer,
      additionalData: aad.buffer as ArrayBuffer,
    },
    key,
    cipher.buffer as ArrayBuffer
  );

  const text = new TextDecoder().decode(plainBuf);
  return JSON.parse(text) as T;
}
