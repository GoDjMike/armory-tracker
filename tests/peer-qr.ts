// Feasibility check only. Simulate the two optical transfers with strings.
// No HTTP signaling, external ICE servers, actual camera or inventory access.
import { CHANNEL, connection, gather } from "../src/peer/channel";

async function encode(sdp: string) {
  const compressed = new Blob([sdp]).stream().pipeThrough(new CompressionStream("gzip"));
  const bytes = new Uint8Array(await new Response(compressed).arrayBuffer());
  const text = "AT1:" + btoa(String.fromCharCode(...bytes));
  if (text.length > 2331) throw new Error("Would require multiple QR frames at error correction M");
  return text;
}

async function decode(text: string) {
  const bytes = Uint8Array.from(atob(text.slice(4)), c => c.charCodeAt(0));
  return new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"))).text();
}

async function test() {
  const desktop = connection();
  const tablet = connection();
  try {
    const channel = desktop.createDataChannel(CHANNEL);
    const echo = new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("ICE failed to connect")), 15000);
      tablet.ondatachannel = ({ channel: incoming }) => {
        incoming.onmessage = event => incoming.send(event.data);
      };
      channel.onopen = () => channel.send("test-only");
      channel.onmessage = event => {
        clearTimeout(timer);
        if (event.data === "test-only") resolve();
        else reject(new Error("Wrong echo"));
      };
    });
    const offer = await encode(await gather(desktop, await desktop.createOffer()));
    await tablet.setRemoteDescription({ type: "offer", sdp: await decode(offer) });
    const answer = await encode(await gather(tablet, await tablet.createAnswer()));
    await desktop.setRemoteDescription({ type: "answer", sdp: await decode(answer) });
    await echo;
    return "PASS offer=" + offer.length + " answer=" + answer.length;
  } finally {
    desktop.close();
    tablet.close();
  }
}

test().catch(error => String(error)).then(body =>
  fetch(location.pathname + "/result", { method: "POST", body }));
