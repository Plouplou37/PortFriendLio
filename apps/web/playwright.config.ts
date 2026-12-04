import { defineConfig, devices } from '@playwright/test';

/*
 * End-to-end tests. By default they run against the full stack behind Caddy
 * (`just up`, then `pnpm e2e` from the repo root). Set BASE_URL to test something else,
 * such as `pnpm --filter web start` on http://localhost:3000.
 */
const baseURL = process.env.BASE_URL ?? 'https://localhost:8443';
const isCI = Boolean(process.env.CI);

export default defineConfig({
  testDir: './e2e',
  outputDir: './test-results',
  fullyParallel: true,
  forbidOnly: isCI,
  retries: isCI ? 1 : 0,
  reporter: [
    ['html', { outputFolder: './playwright-report', open: 'never' }],
    isCI ? ['github'] : ['list'],
  ],
  use: {
    baseURL,
    // Caddy's local certificate authority isn't trusted on CI runners.
    ignoreHTTPSErrors: true,
    // Each test starts from the network, never from a service worker's cache.
    serviceWorkers: 'block',
    locale: 'fr-FR',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'] } },
    { name: 'mobile', use: { ...devices['Pixel 7'] } },
  ],
});
