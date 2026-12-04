import { expect, test, type APIRequestContext, type Page } from '@playwright/test';

declare global {
  interface Window {
    cspViolations: string[];
  }
}

// Records every Content Security Policy violation, so a test can assert there were none.
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    window.cspViolations = [];
    document.addEventListener('securitypolicyviolation', (event) => {
      window.cspViolations.push(`${event.violatedDirective} ${event.blockedURI}`);
    });
  });
});

async function expectNoCspViolations(page: Page) {
  expect(await page.evaluate(() => window.cspViolations)).toEqual([]);
}

test('the landing page opens in French', async ({ page }) => {
  await page.goto('/');

  await expect(page).toHaveURL(/\/fr$/);
  await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
  await expect(
    page.getByRole('heading', { level: 1, name: 'Ensemble, on construit mieux' }),
  ).toBeVisible();
  await expect(
    page.getByRole('figure', { name: 'Exemple d’opération partagée dans un cercle' }),
  ).toBeVisible();
  await expectNoCspViolations(page);
});

test('the language switcher opens the page in English', async ({ page }) => {
  await page.goto('/fr');
  await page.getByRole('link', { name: 'English' }).click();

  await expect(page).toHaveURL(/\/en$/);
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await expect(
    page.getByRole('heading', { level: 1, name: 'Building together, better' }),
  ).toBeVisible();
  await expect(page.getByRole('link', { name: 'English' })).toHaveAttribute('aria-current', 'true');
  await expectNoCspViolations(page);
});

test('the theme toggle switches to dark mode and remembers it', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/fr');
  const html = page.locator('html');
  await expect(html).not.toHaveClass(/\bdark\b/);

  await page.getByRole('button', { name: 'Changer de thème' }).click();
  await page.getByRole('menuitemradio', { name: 'Sombre' }).click();
  await expect(html).toHaveClass(/\bdark\b/);

  await page.reload();
  await expect(html).toHaveClass(/\bdark\b/);

  await page.getByRole('button', { name: 'Changer de thème' }).click();
  await page.getByRole('menuitemradio', { name: 'Clair' }).click();
  await expect(html).not.toHaveClass(/\bdark\b/);
  await expectNoCspViolations(page);
});

type ServiceState = 'ok' | 'unreachable' | 'unavailable';

/** What the status page should show for an endpoint, asked directly to the server. */
async function expectedState(request: APIRequestContext, path: string): Promise<ServiceState> {
  const response = await request.get(path);
  if (response.status() === 503) return 'unavailable';
  const body: unknown = await response.json().catch(() => null);
  const isHealthy =
    response.ok() && typeof body === 'object' && body !== null && 'status' in body
      ? body.status === 'ok'
      : false;
  return isHealthy ? 'ok' : 'unreachable';
}

test('the status page reports what the API answers', async ({ page, request }) => {
  const api = await expectedState(request, '/api/health');
  const database = api === 'ok' ? await expectedState(request, '/api/health/ready') : 'unreachable';

  await page.goto('/fr/status');
  await expect(page.getByRole('heading', { level: 1, name: 'État du service' })).toBeVisible();
  await expect(page.getByTestId('status-api')).toHaveAttribute('data-state', api);
  await expect(page.getByTestId('status-database')).toHaveAttribute('data-state', database);
  await expect(page.getByText(/^Dernière vérification à \d{2}:\d{2}:\d{2}$/)).toBeVisible();
  await expectNoCspViolations(page);
});

test('an unknown page answers 404 in the visitor’s language', async ({ page }) => {
  const response = await page.goto('/en/no-such-page');

  expect(response?.status()).toBe(404);
  await expect(page.getByRole('heading', { level: 1, name: 'Page not found' })).toBeVisible();
  await expectNoCspViolations(page);
});

test('every page carries a fresh CSP nonce that all its scripts use', async ({ request }) => {
  const nonces = new Set<string>();

  for (const path of ['/fr', '/fr', '/en/status']) {
    const response = await request.get(path);
    expect(response.ok()).toBe(true);

    const policy = response.headers()['content-security-policy'] ?? '';
    expect(policy).toContain("'strict-dynamic'");
    expect(policy).not.toContain('unsafe-inline');
    const nonce = /'nonce-([^']+)'/.exec(policy)?.[1];
    expect(nonce, 'nonce in the CSP header').toBeTruthy();
    nonces.add(nonce!);

    const scriptTags = (await response.text()).match(/<script\b[^>]*>/g) ?? [];
    expect(scriptTags.length).toBeGreaterThan(0);
    for (const tag of scriptTags) expect(tag).toContain(`nonce="${nonce}"`);
  }

  expect(nonces.size).toBe(3);
});

test('the healthcheck answers ok', async ({ request }) => {
  const response = await request.get('/healthz');

  expect(response.status()).toBe(200);
  expect(await response.text()).toBe('ok');
  expect(response.headers()['cache-control']).toBe('no-store');
});
