// Run with node tests/peer-browser.mjs. Uses an isolated Chromium profile.
import { build } from "esbuild";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

const qr = process.argv.includes("--qr");
const labels = process.argv.includes("--labels");
const bundle = await build({
  entryPoints: [labels ? "tests/labels.ts" : qr ? "tests/peer-qr.ts" : "tests/peer-browser.ts"], write: false, bundle: true, platform: "browser",
  define: { "import.meta.env": "{}", LABELS: labels ? await readFile(process.argv[3], "utf8") : "{}" },
});
const browser = process.env.CHROME_PATH || (process.platform === "win32"
  ? "C:/Program Files/Google/Chrome/Application/chrome.exe" : "chromium");
const profile = await mkdtemp(join(tmpdir(), "armory-rtc-"));
const nonce = crypto.randomUUID();
let finish;
const result = new Promise(resolve => { finish = resolve; });
const server = createServer((req, res) => {
  if (req.url === "/" + nonce) return res.end('<script src="/' + nonce + '.js"></script>');
  if (req.url === "/" + nonce + ".js") {
    res.setHeader("Content-Type", "application/javascript");
    return res.end(bundle.outputFiles[0].contents);
  }
  if (req.method === "POST" && req.url === "/" + nonce + "/result") {
    let text = "";
    req.on("data", chunk => { text += chunk; });
    req.on("end", () => { res.end(); finish(text); });
    return;
  }
  res.writeHead(404).end();
});
await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
const child = spawn(browser, ["--headless", "--no-first-run", "--no-default-browser-check",
  "--disable-background-networking", "--user-data-dir=" + profile,
  "http://127.0.0.1:" + server.address().port + "/" + nonce],
  { windowsHide: true, stdio: "ignore" });
child.on("error", err => finish(err.message));
const timer = setTimeout(() => finish("Chromium test timed out"), 35000);
try {
  const message = await result;
  if (labels) {
    if (message !== "PASS") throw new Error(message);
    console.log("PASS: rendered QR, Code 128 photo and rotated label");
  } else if (qr) {
    if (!/^PASS offer=\d+ answer=\d+$/.test(message)) throw new Error(message);
    console.log(message, "bytes of text, two simulated scans, direct data channel verified");
  } else {
    if (message !== "PASS") throw new Error(message);
    console.log("PASS: WebRTC data channel, concurrent transfers, route loss, HTTP fallback and teardown");
  }
} finally {
  clearTimeout(timer);
  server.close();
  if (child.pid && child.exitCode === null) {
    const done = new Promise(resolve => child.once("exit", resolve));
    child.kill();
    await done;
  }
  await rm(profile, { recursive: true, force: true, maxRetries: 6, retryDelay: 200 });
}
