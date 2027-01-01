import type {
  AssetDto,
  AssetPhotoDto,
  MobileBootstrapResponse,
  MobileE2eEnvelope,
  MobilePairRequestResponse,
  MobilePairStatusResponse,
  MobilePingResponse,
  MobilePinUnlockResponse,
  MobileSyncBatchRequest,
  MobileSyncBatchResponse,
} from "../types/models";
import { decryptEnvelope, encryptEnvelope, isWebCryptoAvailable } from "./e2eCrypto";
import { peerRequest, startPeer } from "../peer/mobile";

/**
 * Thrown specifically when the desktop explicitly returns 401 or 404, meaning the
 * ephemeral session ended, timed out, or this device was revoked.
 * Distinct from network/timeout errors (Wi-Fi vault dead zones!).
 */
export class SessionExpiredError extends Error {
  public readonly status: number;
  constructor(status: number, message: string) {
    super(message);
    this.name = "SessionExpiredError";
    this.status = status;
  }
}

export interface MobileSessionContext {
  slug: string;
  deviceToken: string;
  e2eKeyB64: string | null;
  useE2e: boolean;
}

function sessionBase(slug: string): string {
  return `/s/${encodeURIComponent(slug)}/api`;
}

async function fetchWithTimeout(
  url: string,
  options: RequestInit = {},
  timeoutMs = 8000
): Promise<Response> {
  const ctrl = new AbortController();
  const timer = window.setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    return await fetch(url, {
      ...options,
      signal: ctrl.signal,
    });
  } catch {
    throw new Error("Cannot reach the desktop. Check your connection and the mobile session.");
  } finally {
    window.clearTimeout(timer);
  }
}

async function parseResponse<T>(res: Response): Promise<T> {
  const text = await res.text();
  if (res.status === 401 || res.status === 404) {
    let msg = `Session closed or expired (HTTP ${res.status}).`;
    try {
      const parsed = JSON.parse(text);
      if (parsed?.message) msg = parsed.message;
      else if (parsed?.error) msg = parsed.error;
    } catch {
      if (text) msg = text;
    }
    throw new SessionExpiredError(res.status, msg);
  }
  let parsed;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new Error(`Unexpected response (HTTP ${res.status}). Check the mobile proxy and scan a new code.`);
  }
  if (!res.ok) throw new Error(parsed?.message || parsed?.error || `HTTP ${res.status}`);
  return parsed as T;
}

function shouldUseE2e(ctx: MobileSessionContext): boolean {
  return Boolean(ctx.useE2e && ctx.e2eKeyB64 && isWebCryptoAvailable());
}

/**
 * Sends an authenticated session request:
 * - When E2E AES-256-GCM is active (`https` / `localhost` + `#k=` key), wraps
 *   `{ method, path, body }` inside `POST /s/<slug>/api/e2e` and decrypts the response.
 * - Otherwise (plain LAN HTTP), uses direct `/s/<slug>/api<path>` with Bearer device_token.
 */
async function callSessionApi<T>(
  ctx: MobileSessionContext,
  method: "GET" | "POST",
  path: string,
  body?: unknown,
  timeoutMs = 12000
): Promise<T> {
  const send = async (verb: "POST" | "GET", route: string, data?: string) => {
    if (path !== "/peer" && path !== "/pin-unlock") {
      const viaPeer = peerRequest({
        method: verb, path: route, token: ctx.deviceToken, body: data,
      }, timeoutMs);
      if (viaPeer) {
        try {
          return await viaPeer;
        } catch (error) {
          // A POST may already have committed. Leave its operation ID in the
          // durable sync queue rather than duplicating it during failover.
          if (method !== "GET") throw error;
        }
      }
    }
    return fetchWithTimeout(`${sessionBase(ctx.slug)}${route}`, {
      method: verb,
      headers: { Authorization: `Bearer ${ctx.deviceToken}`, "Content-Type": "application/json" },
      body: data, cache: "no-store",
    }, timeoutMs);
  };

  if (shouldUseE2e(ctx) && ctx.e2eKeyB64) {
    const inner = body !== undefined ? { method, path, body } : { method, path };
    const env = await encryptEnvelope(ctx.e2eKeyB64, ctx.slug, inner);
    const res = await send("POST", "/e2e", JSON.stringify(env));
    const respEnv = await parseResponse<MobileE2eEnvelope>(res);
    const decrypted = await decryptEnvelope<T & { error?: string; message?: string; status?: number }>(
      ctx.e2eKeyB64,
      ctx.slug,
      respEnv
    );
    if (
      decrypted &&
      typeof decrypted === "object" &&
      "error" in decrypted &&
      decrypted.error
    ) {
      if (decrypted.status === 401 || decrypted.status === 404) {
        throw new SessionExpiredError(decrypted.status, decrypted.error);
      }
      throw new Error(decrypted.error);
    }
    return decrypted;
  }

  const res = await send(method, path, method === "POST" ? JSON.stringify(body ?? {}) : undefined);
  return parseResponse<T>(res);
}

export const mobileApi = {
  connectPeer(ctx: MobileSessionContext, status: (direct: boolean) => void) {
    return startPeer(ctx.deviceToken, sdp =>
      callSessionApi<{ sdp: string }>(ctx, "POST", "/peer", { sdp }, 15000), status);
  },
  // --- Unauthenticated Ephemeral Pairing Endpoints ---
  async requestPairing(
    slug: string,
    params: { pairing_token: string; device_id: string; device_name: string }
  ): Promise<MobilePairRequestResponse> {
    const res = await fetchWithTimeout(
      `${sessionBase(slug)}/pair/request`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(params),
        cache: "no-store",
      },
      10000
    );
    return parseResponse<MobilePairRequestResponse>(res);
  },

  async pollPairingStatus(
    slug: string,
    pendingId: string,
    deviceId: string
  ): Promise<MobilePairStatusResponse> {
    const res = await fetchWithTimeout(
      `${sessionBase(slug)}/pair/status?pending_id=${encodeURIComponent(
        pendingId
      )}&device_id=${encodeURIComponent(deviceId)}`,
      { cache: "no-store" },
      6000
    );
    return parseResponse<MobilePairStatusResponse>(res);
  },

  // --- Authenticated Zero-Trust Session Endpoints (E2E or LAN Direct) ---
  async pinUnlock(
    ctx: MobileSessionContext,
    pin: string
  ): Promise<MobilePinUnlockResponse> {
    return callSessionApi<MobilePinUnlockResponse>(
      ctx,
      "POST",
      "/pin-unlock",
      { pin },
      10000
    );
  },

  async ping(ctx: MobileSessionContext): Promise<MobilePingResponse> {
    return callSessionApi<MobilePingResponse>(ctx, "GET", "/ping", undefined, 5000);
  },

  async bootstrap(ctx: MobileSessionContext): Promise<MobileBootstrapResponse> {
    return callSessionApi<MobileBootstrapResponse>(
      ctx,
      "GET",
      "/bootstrap",
      undefined,
      18000
    );
  },

  async lookupAsset(
    ctx: MobileSessionContext,
    code: string
  ): Promise<AssetDto | null> {
    return callSessionApi<AssetDto | null>(
      ctx,
      "GET",
      `/assets/lookup?code=${encodeURIComponent(code)}`,
      undefined,
      6000
    );
  },

  async listAssetPhotos(
    ctx: MobileSessionContext,
    assetId: string
  ): Promise<AssetPhotoDto[]> {
    return callSessionApi<AssetPhotoDto[]>(
      ctx,
      "GET",
      `/assets/${encodeURIComponent(assetId)}/photos`,
      undefined,
      8000
    );
  },

  async syncBatch(
    ctx: MobileSessionContext,
    req: MobileSyncBatchRequest
  ): Promise<MobileSyncBatchResponse> {
    return callSessionApi<MobileSyncBatchResponse>(
      ctx,
      "POST",
      "/sync-batch",
      req,
      25000
    );
  },

  async endSession(ctx: MobileSessionContext): Promise<{ ended?: boolean; ok?: boolean }> {
    return callSessionApi<{ ended?: boolean; ok?: boolean }>(
      ctx,
      "POST",
      "/end-session",
      {},
      6000
    );
  },

  async photo(ctx: MobileSessionContext, photoId: string): Promise<Blob> {
    const path = `/photos/${encodeURIComponent(photoId)}/raw`;
    const direct = peerRequest({ token: ctx.deviceToken, method: "GET", path }, 15000);
    const response = await direct?.catch(() => null) ?? await fetchWithTimeout(
      sessionBase(ctx.slug) + path,
      { headers: { Authorization: `Bearer ${ctx.deviceToken}` }, cache: "no-store" },
      15000
    );
    if (!response.ok) throw new Error("Photo unavailable");
    return response.blob();
  },
};
