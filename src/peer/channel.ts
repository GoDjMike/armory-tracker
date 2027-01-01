// Ordered, reliable data only. No camera/microphone permissions or third-party ICE service.
export const CHANNEL = "armory.inventory.v1";
export const MAX_FRAME = 16 * 1024;
const MAX_MESSAGE = 26 * 1024 * 1024;
const MAX_BUFFERED = 512 * 1024;

export function connection() {
  // Optional site-owned STUN endpoint built into both bundles. Never use a
  // public default. An invalid deployment setting must not break local ICE.
  const stun = import.meta.env?.VITE_ARMORY_STUN_URL?.trim();
  if (stun && /^stun:[a-z0-9.-]+(:\d{1,5})?$/i.test(stun)) {
    try {
      return new RTCPeerConnection({ iceServers: [{ urls: stun }] });
    } catch {
      // The browser can reject the endpoint or disallow STUN by policy.
    }
  }
  return new RTCPeerConnection({ iceServers: [] });
}

// Exchange a full description once so existing HTTP proxies need no new protocol.
export async function gather(pc: RTCPeerConnection, description: RTCSessionDescriptionInit) {
  await pc.setLocalDescription(description);
  if (pc.iceGatheringState !== "complete") {
    await new Promise<void>((resolve) => {
      const done = () => {
        clearTimeout(timer);
        pc.removeEventListener("icegatheringstatechange", check);
        resolve();
      };
      const check = () => {
        if (pc.iceGatheringState === "complete") done();
      };
      const timer = setTimeout(done, 3500);
      pc.addEventListener("icegatheringstatechange", check);
      check();
    });
  }
  const sdp = pc.localDescription?.sdp;
  if (!sdp || !sdp.includes("a=candidate:") || sdp.length > 32768) {
    throw new Error("No usable ICE candidates");
  }
  return sdp;
}

export interface PeerRequest {
  method: "GET" | "POST";
  token: string;
  path: string;
  body?: string;
}
export interface PeerResponse {
  status: number;
  body: string;
  binary: boolean;
  contentType: string | null;
}

// Each SCTP message begins with 0 (more) or 1 (last). Serialize sends so
// concurrent lookups cannot interleave fragments of a photo or a sync batch.
export function frameChannel(
  channel: RTCDataChannel,
  receive: (id: number, payload: unknown) => void,
  close: () => void
) {
  channel.binaryType = "arraybuffer";
  channel.bufferedAmountLowThreshold = MAX_BUFFERED / 2;
  let chunks: Uint8Array[] = [];
  let length = 0;
  channel.onmessage = ({ data }) => {
    try {
      if (!(data instanceof ArrayBuffer) || data.byteLength < 2 || data.byteLength > MAX_FRAME)
        throw new Error("Bad frame");
      const bytes = new Uint8Array(data);
      length += bytes.length - 1;
      if (bytes[0] > 1 || length > MAX_MESSAGE) throw new Error("Bad message");
      chunks.push(bytes.subarray(1));
      if (bytes[0] === 0) return;
      const joined = new Uint8Array(length);
      let offset = 0;
      for (const chunk of chunks) {
        joined.set(chunk, offset);
        offset += chunk.length;
      }
      chunks = [];
      length = 0;
      const { id, payload } = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(joined));
      if (!Number.isSafeInteger(id) || id < 1) throw new Error("Bad request ID");
      receive(id, payload);
    } catch {
      close();
    }
  };
  channel.onerror = channel.onclose = close;

  let writing = Promise.resolve();
  return (id: number, payload: unknown) => {
    writing = writing.then(async () => {
      const bytes = new TextEncoder().encode(JSON.stringify({ id, payload }));
      if (bytes.length > MAX_MESSAGE) throw new Error("Message too large");
      for (let start = 0; start < bytes.length; start += MAX_FRAME - 1) {
        if (channel.bufferedAmount > MAX_BUFFERED) {
          await new Promise<void>((resolve, reject) => {
            const finish = () => {
              clearTimeout(timer);
              channel.removeEventListener("bufferedamountlow", finish);
              channel.removeEventListener("close", finish);
              if (channel.bufferedAmount <= MAX_BUFFERED && channel.readyState === "open") resolve();
              else reject(new Error("Peer stalled"));
            };
            const timer = setTimeout(finish, 5000);
            channel.addEventListener("bufferedamountlow", finish);
            channel.addEventListener("close", finish);
          });
        }
        const part = bytes.subarray(start, start + MAX_FRAME - 1);
        const frame = new Uint8Array(part.length + 1);
        frame[0] = Number(start + part.length === bytes.length);
        frame.set(part, 1);
        channel.send(frame);
      }
    }).catch(close);
    return writing;
  };
}
