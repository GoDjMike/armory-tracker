import { answerOffer } from "../src/peer/desktop";
import { peerRequest } from "../src/peer/mobile";
import { mobileApi } from "../src/mobile/mobileApi";

const report = window.fetch.bind(window);
const wait = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));
async function until(check: () => boolean) {
  for (let i = 0; i < 400; i++) {
    if (check()) return;
    await wait(50);
  }
  throw new Error("Peer did not reach expected state");
}

async function test() {
  let up = false;
  let ready = false;
  let down = false;
  let httpCalls = 0;
  let receivedUpload = false;
  let hangup = () => {};
  const ctx = { slug: "test", deviceToken: "device", useE2e: false, e2eKeyB64: null };
  const sample = "Inspection ✓ ".repeat(110000);
  window.fetch = async (url, options) => {
    if (String(url).endsWith("/peer")) {
      const { sdp } = JSON.parse(String(options?.body));
      return new Promise<Response>(resolve => {
        hangup = answerOffer(sdp,
          async sdp => { resolve(Response.json({ sdp })); },
          async (request: any) => {
            if (request.token !== "device") throw new Error("Wrong token");
            if (request.path === "/photos/test/raw") {
              return { status: 200, contentType: "image/jpeg", binary: true, body: btoa("photo") };
            }
            if (request.path === "/sync-batch") {
              if (JSON.parse(request.body).sample !== sample) throw new Error("Bad payload");
              receivedUpload = true;
              hangup(); // Lost acknowledgement must not replay an ambiguous write.
            }
            const body = request.path === "/bootstrap" ? { sample } : { ok: true };
            return { status: 200, contentType: "application/json", binary: false, body: JSON.stringify(body) };
          }, open => { ready = open; });
      });
    }
    httpCalls++;
    if (!down) throw new Error("Original route unavailable");
    return Response.json({ ok: true });
  };
  const stop = mobileApi.connectPeer(ctx, open => { up = open; });
  try {
    await until(() => up && ready);
    if (peerRequest({ token: "other", method: "GET", path: "/ping" }, 100)) throw new Error("Mixed sessions");
    const [inventory, ping] = await Promise.all([mobileApi.bootstrap(ctx), mobileApi.ping(ctx)]);
    if ((inventory as any).sample !== sample || !ping.ok || httpCalls) throw new Error("Failed direct reads");
    const photo = await mobileApi.photo(ctx, "test");
    if (photo.type !== "image/jpeg" || await photo.text() !== "photo") throw new Error("Failed photo");
    await mobileApi.syncBatch(ctx, { sample } as any).catch(() => {});
    await until(() => !up && !ready);
    if (!receivedUpload || httpCalls) throw new Error("Upload missing or replayed");
    down = true;
    if (!(await mobileApi.ping(ctx)).ok || Number(httpCalls) !== 1) throw new Error("Failed fallback");
    window.dispatchEvent(new Event("online"));
    await until(() => up && ready);
    if (!(await mobileApi.ping(ctx)).ok || Number(httpCalls) !== 1) throw new Error("Failed reconnect");
  } finally {
    stop();
    hangup();
  }
}
test().then(() => "PASS", error => String(error)).then(body =>
  report(location.pathname + "/result", { method: "POST", body }));
