import { CHANNEL, connection, frameChannel, gather, type PeerRequest, type PeerResponse } from "./channel";

type Signal = (sdp: string) => Promise<{ sdp: string }>;
type Pending = { resolve: (response: Response) => void; reject: (error: Error) => void };
type Active = {
  token: string;
  send: (request: PeerRequest, timeout: number) => Promise<Response>;
};
let active: Active | undefined;

export function peerRequest(request: PeerRequest, timeout: number) {
  return active?.token === request.token ? active.send(request, timeout) : undefined;
}

// A new offer is signaled over the original session on every reconnect.
// Negotiation runs in the background and never blocks the first inventory load.
export function startPeer(token: string, signal: Signal, status: (direct: boolean) => void) {
  if (typeof RTCPeerConnection === "undefined") return () => {};
  let stopped = false;
  let retry: ReturnType<typeof setTimeout> | undefined;
  let disconnect: (() => void) | undefined;
  let delay = 5000;

  const connect = () => {
    clearTimeout(retry);
    if (stopped || disconnect) return;
    let pc: RTCPeerConnection;
    try {
      pc = connection();
    } catch {
      return;
    }
    const pending = new Map<number, Pending>();
    let closed = false;
    let nextId = 0;
    const close = () => {
      if (closed) return;
      closed = true;
      clearTimeout(deadline);
      pc.close();
      disconnect = undefined;
      if (active?.token === token) active = undefined;
      for (const call of pending.values()) call.reject(new Error("Direct connection interrupted"));
      pending.clear();
      if (!stopped) {
        status(false);
        retry = setTimeout(connect, delay);
        delay = Math.min(delay * 2, 120000);
      }
    };
    disconnect = close;
    const deadline = setTimeout(close, 23000);
    pc.onconnectionstatechange = () => {
      if (["closed", "failed", "disconnected"].includes(pc.connectionState)) close();
    };
    void (async () => {
      const channel = pc.createDataChannel(CHANNEL, { ordered: true });
      const write = frameChannel(channel, (id, payload) => {
        const call = pending.get(id);
        if (!call) return;
        const { status, body, binary, contentType } = payload as PeerResponse;
        const data = binary ? Uint8Array.from(atob(body), c => c.charCodeAt(0)) : body;
        const response = new Response(data, {
          status, headers: { "Content-Type": contentType || "application/json" }
        });
        pending.delete(id);
        call.resolve(response);
      }, close);
      channel.onopen = () => {
        if (closed) return;
        clearTimeout(deadline);
        delay = 5000;
        active = {
          token,
          send(request, timeout) {
            if (pending.size >= 16) return Promise.reject(new Error("Peer is busy"));
            const id = ++nextId;
            const timer = setTimeout(close, timeout);
            return new Promise<Response>((resolve, reject) => {
              pending.set(id, { resolve, reject });
              void write(id, request);
            }).finally(() => clearTimeout(timer));
          },
        };
        status(true);
      };
      const offer = await gather(pc, await pc.createOffer());
      if (closed) return;
      const { sdp } = await signal(offer);
      if (!closed) await pc.setRemoteDescription({ type: "answer", sdp });
    })().catch(close);
  };
  connect();
  window.addEventListener("online", connect);
  window.addEventListener("pageshow", connect);
  return () => {
    stopped = true;
    window.removeEventListener("online", connect);
    window.removeEventListener("pageshow", connect);
    clearTimeout(retry);
    disconnect?.();
  };
}
