import { createSerwistRoute } from '@serwist/turbopack';

/**
 * Serves the service worker (service-worker/sw.ts) at /serwist/sw.js. It is bundled
 * with esbuild and prerendered by `next build`, so the server never builds it at runtime.
 */
export const serviceWorkerRoute = createSerwistRoute({
  swSrc: 'service-worker/sw.ts',
  // The native binary on every platform: esbuild-wasm is not installed.
  useNativeEsbuild: true,
});
