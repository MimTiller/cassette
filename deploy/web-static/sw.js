// RWND's service worker. It makes the site installable and receives web push (the server sends them once push is switched on).
// It does NOT cache the app: the wasm bundle is large and its file names change every release, so every load goes to the network.
self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));
self.addEventListener('fetch', () => {});

// A push carries JSON: { title, body, url, tag }. Shown even when no tab is open.
self.addEventListener('push', (event) => {
  let data = {};
  try { data = event.data ? event.data.json() : {}; } catch (_) { data = { body: event.data && event.data.text() }; }
  event.waitUntil(self.registration.showNotification(data.title || 'RWND', {
    body: data.body || '',
    tag: data.tag || undefined,
    icon: '/icons/icon-any-192.png',
    // Android shows only the shape of this one, so it is a silhouette.
    badge: '/icons/icon-badge-96.png',
    data: { url: data.url || '/' },
  }));
});

// Tapping one focuses the open tab if there is one, or opens the app.
self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const url = (event.notification.data && event.notification.data.url) || '/';
  event.waitUntil((async () => {
    const tabs = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
    for (const tab of tabs) {
      if ('focus' in tab) { await tab.focus(); if ('navigate' in tab && url !== '/') { try { await tab.navigate(url); } catch (_) {} } return; }
    }
    await self.clients.openWindow(url);
  })());
});
