// Armory Tracker Mobile — Offline-First Service Worker (Phase 3)
// Safely caches relative app shell assets under any ephemeral /s/<slug>/ path
// while NEVER caching /api/ calls or secret pairing links.

const CACHE_NAME = "mo-armory-mobile-v3";

self.addEventListener("install", (event) => {
  event.waitUntil(self.skipWaiting());
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((k) => k !== CACHE_NAME)
            .map((k) => caches.delete(k))
        )
      )
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;

  const url = new URL(req.url);

  // Never intercept or cache API calls or pairing query links
  if (url.pathname.includes("/api/") || url.searchParams.has("pair")) {
    return;
  }

  // Only cache same-origin static shell files (mobile, assets, manifest)
  if (url.origin !== self.location.origin) return;

  event.respondWith(
    fetch(req)
      .then((res) => {
        if (res && res.ok) {
          const clone = res.clone();
          caches.open(CACHE_NAME).then((cache) => {
            cache.put(req, clone).catch(() => undefined);
          });
        }
        return res;
      })
      .catch(async () => {
        const cached = await caches.match(req);
        if (cached) return cached;
        if (req.mode === "navigate") {
          // Try matching the scoped mobile shell without query params
          const cleanReq = new Request(url.origin + url.pathname);
          const cleanHit = await caches.match(cleanReq);
          if (cleanHit) return cleanHit;
        }
        return new Response("Offline — Armory Companion shell not cached yet.", {
          status: 503,
          headers: { "Content-Type": "text/plain" },
        });
      })
  );
});
