/// <reference lib="webworker" />
import {
  CacheFirst,
  ExpirationPlugin,
  NetworkOnly,
  Serwist,
  StaleWhileRevalidate,
  type PrecacheEntry,
  type SerwistGlobalConfig,
} from 'serwist';

/*
 * The PortFriendLio service worker: installable app, fast repeat visits, and no private
 * data at rest in the browser.
 *
 * Pages and API responses will hold portfolios, so they always go to the network and are
 * never written to Cache Storage, where they would outlive a sign-out. Only public build
 * assets are cached: hashed JavaScript and CSS, fonts and images.
 */

declare global {
  interface WorkerGlobalScope extends SerwistGlobalConfig {
    // Replaced at build time by the list of build assets to precache.
    __SW_MANIFEST: (PrecacheEntry | string)[] | undefined;
  }
}

declare const self: ServiceWorkerGlobalScope;

const DAY_IN_SECONDS = 24 * 60 * 60;

const serwist = new Serwist({
  precacheEntries: self.__SW_MANIFEST,
  skipWaiting: true,
  clientsClaim: true,
  // Starts page requests while the worker boots, since pages always hit the network.
  navigationPreload: true,
  disableDevLogs: true,
  // The first matching rule wins.
  runtimeCaching: [
    {
      // Private data: never cached.
      matcher: ({ url, sameOrigin }) => sameOrigin && url.pathname.startsWith('/api/'),
      handler: new NetworkOnly(),
    },
    {
      // Pages: never cached either, since they will show private data too.
      matcher: ({ request }) => request.mode === 'navigate',
      handler: new NetworkOnly(),
    },
    {
      // Build assets have a content hash in their name, so a cached copy never goes stale.
      matcher: ({ url, sameOrigin }) => sameOrigin && url.pathname.startsWith('/_next/static/'),
      handler: new CacheFirst({
        cacheName: 'static-assets',
        plugins: [new ExpirationPlugin({ maxEntries: 256, maxAgeSeconds: 30 * DAY_IN_SECONDS })],
      }),
    },
    {
      matcher: ({ request, sameOrigin }) =>
        sameOrigin && (request.destination === 'image' || request.destination === 'font'),
      handler: new StaleWhileRevalidate({
        cacheName: 'media',
        plugins: [new ExpirationPlugin({ maxEntries: 64, maxAgeSeconds: 7 * DAY_IN_SECONDS })],
      }),
    },
  ],
});

serwist.addEventListeners();
