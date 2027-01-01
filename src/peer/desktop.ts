import { invoke } from "@tauri-apps/api/core";
import { CHANNEL, connection, frameChannel, gather, type PeerResponse } from "./channel";
import type { PairedMobileDeviceDto } from "../types/models";

// The remote browser can supply a mobile request only. The command and the
// peer binding always come from the desktop, never from the wire message.
export function answerOffer(
  sdp: string,
  answer: (sdp: string) => Promise<void>,
  dispatch: (request: unknown) => Promise<PeerResponse>,
  onOpen: (open: boolean) => void
) {
  const pc = connection();
  let accepted = false;
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    clearTimeout(deadline);
    pc.close();
    onOpen(false);
  };
  const deadline = setTimeout(close, 20000);
  pc.onconnectionstatechange = () => {
    if (["closed", "failed", "disconnected"].includes(pc.connectionState)) close();
  };
  pc.ondatachannel = ({ channel }) => {
    if (accepted || channel.label !== CHANNEL || !channel.ordered) {
      channel.close();
      return;
    }
    accepted = true;
    clearTimeout(deadline);
    let pending = 0;
    const send = frameChannel(channel, (id, payload) => {
      if (closed || ++pending > 16) return close();
      void dispatch(payload)
        .then(response => closed ? undefined : send(id, response))
        .catch(close)
        .finally(() => pending--);
    }, close);
    onOpen(true);
  };
  void (async () => {
    await pc.setRemoteDescription({ type: "offer", sdp });
    const local = await gather(pc, await pc.createAnswer());
    if (!closed) await answer(local);
  })().catch(close);
  return close;
}

const peers = new Map<string, () => void>();
const connected = new Set<string>();

export function reconcilePeers(devices: PairedMobileDeviceDto[]) {
  const live = new Set(devices.map(d => d.peer_id));
  for (const [id, close] of peers) {
    if (!live.has(id)) {
      close();
      peers.delete(id);
    }
  }
  if (typeof RTCPeerConnection === "undefined") return;
  for (const { peer_id: peerId, peer_offer } of devices) {
    if (!peerId || !peer_offer || peers.has(peerId)) continue;
    try {
      peers.set(peerId, answerOffer(
        peer_offer,
        sdp => invoke("answer_mobile_peer", { peerId, sdp }),
        request => invoke("mobile_peer_request", { peerId, request }),
        open => { if (open) connected.add(peerId); else connected.delete(peerId); }
      ));
    } catch {
      // WebRTC may be disabled by device policy. Keep the original route.
    }
  }
}

export const isPeerConnected = (id: string | null) => !!id && connected.has(id);
