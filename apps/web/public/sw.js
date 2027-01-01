// ATLAS service worker.
// The app shell is always fetched from the network first so a rebuilt bundle is
// never shadowed by a stale index.html; the cache is only an offline fallback.
const CACHE = "atlas-shell-v3";
const SHELL = ["/", "/index.html", "/manifest.webmanifest", "/icon-192.svg"];

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(CACHE).then((cache) => cache.addAll(SHELL)).then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET") return;

  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  if (url.pathname.startsWith("/api/")) return; // always live

  // Navigations: network first, cache only when offline.
  if (request.mode === "navigate") {
    event.respondWith(
      fetch(request)
        .then((response) => {
          const copy = response.clone();
          caches.open(CACHE).then((cache) => cache.put("/index.html", copy));
          return response;
        })
        .catch(() => caches.match("/index.html")),
    );
    return;
  }

  // Hashed assets: cache first, then network.
  event.respondWith(
    caches.match(request).then(
      (cached) =>
        cached ||
        fetch(request).then((response) => {
          if (response.ok) {
            const copy = response.clone();
            caches.open(CACHE).then((cache) => cache.put(request, copy));
          }
          return response;
        }),
    ),
  );
});

// Notifications read the local data on this device; there is no push service,
// no server-side scheduler and no key (S4). Browsers may throttle or skip this
// background event, so it never reports a notification as delivered (S5).
function localDateKey(date = new Date()) {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

async function fetchDue(date) {
  const response = await fetch(`/api/due?date=${encodeURIComponent(date)}`, {
    cache: "no-store",
  });
  if (!response.ok) return [];
  const items = await response.json();
  return Array.isArray(items) ? items : [];
}

function dueNotification(items, date) {
  const title =
    items.length === 1
      ? "ATLAS: 1 vencimiento"
      : `ATLAS: ${items.length} vencimientos`;
  const body = items
    .map((item) =>
      item.due_date && item.due_date < date
        ? `${item.text} (venció ${item.due_date})`
        : item.text,
    )
    .join("\n");
  return {
    title,
    options: {
      body,
      tag: `atlas-due-${date}`,
      icon: "/icon-192.svg",
      badge: "/icon-192.svg",
    },
  };
}

self.addEventListener("periodicsync", (event) => {
  if (event.tag !== "atlas-due") return;
  event.waitUntil(
    (async () => {
      if (self.Notification && self.Notification.permission !== "granted") {
        return;
      }
      const date = localDateKey();
      const items = await fetchDue(date);
      if (items.length === 0) return;
      const { title, options } = dueNotification(items, date);
      await self.registration.showNotification(title, options);
    })().catch(() => {
      /* permission denied, throttled or offline: the in-app banner stays */
    }),
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(
    self.clients
      .matchAll({ type: "window", includeUncontrolled: true })
      .then((clients) => {
        for (const client of clients) {
          if ("focus" in client) return client.focus();
        }
        return self.clients.openWindow("/");
      }),
  );
});
