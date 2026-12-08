// Service worker của Lingora AI: đủ để cài như app (PWA) và mở lại khung giao diện khi mạng chập chờn.
// API (/api/...) luôn đi thẳng tới máy chủ, không lưu đệm.

const CACHE = 'lingora-shell-v1';
const SHELL = ['/', '/manifest.webmanifest', '/brand/icon-192.png', '/brand/icon-512.png', '/brand/favicon-32.png'];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(SHELL))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

function putInCache(request, response) {
  if (response.ok) {
    const copy = response.clone();
    caches.open(CACHE).then((cache) => cache.put(request, copy));
  }
  return response;
}

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin || url.pathname.startsWith('/api/')) return;

  // Trang: lấy bản mới, mất mạng thì dùng bản đã lưu.
  if (request.mode === 'navigate') {
    event.respondWith(
      fetch(request)
        .then((response) => putInCache('/', response))
        .catch(() => caches.match('/')),
    );
    return;
  }

  // Tệp đã build có hash trong tên và icon: lưu đệm, dùng lại.
  if (url.pathname.startsWith('/assets/') || url.pathname.startsWith('/brand/')) {
    event.respondWith(
      caches.match(request).then((hit) => hit || fetch(request).then((response) => putInCache(request, response))),
    );
  }
});
