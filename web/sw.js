// Service worker: keeps the app itself on the device, so it opens at once and without a connection.
// Database calls are never stored here (the app has its own offline queue). `cargo xtask build`
// fills in the version and the list of files.
const APP = 'omnitill-__VERSION__';
const PHOTOS = 'ot-img-v1';
const MAX_PHOTOS = 400;
const FILES = [/* __FILES__ */];

self.addEventListener('install', (e) => {
  e.waitUntil(caches.open(APP).then((c) => c.addAll(FILES.map((f) => new Request(f, { cache: 'reload' })))).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (e) => {
  e.waitUntil(caches.keys()
    .then((keys) => Promise.all(keys.filter((k) => k !== APP && k !== PHOTOS).map((k) => caches.delete(k))))
    .then(() => self.clients.claim()));
});

async function photo(req) {
  const c = await caches.open(PHOTOS);
  const hit = await c.match(req);
  if (hit) return hit;
  const res = await fetch(req);
  if (res.ok || res.type === 'opaque') {
    await c.put(req, res.clone());
    const keys = await c.keys();
    await Promise.all(keys.slice(0, Math.max(0, keys.length - MAX_PHOTOS)).map((k) => c.delete(k)));
  }
  return res;
}

async function file(req) {
  const c = await caches.open(APP);
  const hit = await c.match(req.mode === 'navigate' ? 'index.html' : req, { ignoreSearch: true });
  return hit || fetch(req);
}

self.addEventListener('fetch', (e) => {
  const req = e.request, url = new URL(req.url);
  if (req.method !== 'GET') return;
  if (url.pathname.includes('/storage/v1/object/public/')) e.respondWith(photo(req));
  else if (url.origin === location.origin && url.href.startsWith(self.registration.scope) && !/^\/(rest|auth|realtime|storage|__test)\//.test(url.pathname)) e.respondWith(file(req));
});
