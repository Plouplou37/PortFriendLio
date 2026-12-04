import type { Health, Readiness } from '@portfriendlio/api-client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { renderWithIntl } from '@/shared/lib/testing';

import { ServiceStatusPanel } from './service-status-panel';

const { fetchMock } = vi.hoisted(() => ({
  fetchMock: vi.fn<(request: Request) => Promise<Response>>(),
}));

// The real client, with fetch replaced: the test covers the request and the parsing too.
vi.mock('@/shared/api', async () => {
  const { createApiClient } = await import('@portfriendlio/api-client');
  return {
    apiClient: createApiClient({
      baseUrl: 'http://localhost',
      fetch: (request: Request) => fetchMock(request),
    }),
  };
});

// Payloads typed against the generated client, and copied from the API's real answers:
// a shape drift between the API and these fixtures fails the typecheck.
const HEALTHY: Health = { status: 'ok', service: 'api', version: '0.1.0' };
const READY: Readiness = { status: 'ready', database: 'ok' };
const NOT_READY: Readiness = { status: 'unavailable', database: 'unreachable' };

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

/** Answers each health endpoint with its own response. */
function serve(responses: { liveness: () => Response; readiness: () => Response }) {
  fetchMock.mockImplementation((request) => {
    const { pathname } = new URL(request.url);
    if (pathname === '/api/health') return Promise.resolve(responses.liveness());
    if (pathname === '/api/health/ready') return Promise.resolve(responses.readiness());
    return Promise.reject(new Error(`Unexpected request to ${pathname}`));
  });
}

function renderPanel(locale: 'fr' | 'en' = 'en') {
  const queryClient = new QueryClient();
  return renderWithIntl(
    <QueryClientProvider client={queryClient}>
      <ServiceStatusPanel />
    </QueryClientProvider>,
    { locale },
  );
}

async function expectState(testId: 'status-api' | 'status-database', state: string) {
  await waitFor(() => expect(screen.getByTestId(testId)).toHaveAttribute('data-state', state));
}

describe('<ServiceStatusPanel>', () => {
  beforeEach(() => {
    fetchMock.mockReset();
  });

  it('shows both checks as in progress before the first answer', () => {
    fetchMock.mockReturnValue(new Promise(() => {}));
    renderPanel();
    expect(screen.getByTestId('status-api')).toHaveAttribute('data-state', 'checking');
    expect(screen.getByTestId('status-database')).toHaveAttribute('data-state', 'checking');
    expect(screen.getByRole('button', { name: 'Check again' })).toBeDisabled();
  });

  it('shows OK and the API version when everything answers', async () => {
    serve({ liveness: () => json(HEALTHY), readiness: () => json(READY) });
    renderPanel();
    await expectState('status-api', 'ok');
    await expectState('status-database', 'ok');
    expect(screen.getByTestId('status-api')).toHaveTextContent('OK');
    expect(screen.getByText('Version 0.1.0')).toBeInTheDocument();
    expect(screen.getByText(/^Last checked at \d{2}:\d{2}:\d{2}$/)).toBeInTheDocument();
  });

  it('shows the database as unavailable when readiness answers 503', async () => {
    serve({
      liveness: () => json(HEALTHY),
      readiness: () => json(NOT_READY, 503),
    });
    renderPanel('fr');
    await expectState('status-api', 'ok');
    await expectState('status-database', 'unavailable');
    expect(screen.getByTestId('status-database')).toHaveTextContent('Indisponible');
  });

  it('shows both as unreachable when the network request fails', async () => {
    fetchMock.mockRejectedValue(new TypeError('Failed to fetch'));
    renderPanel('fr');
    await expectState('status-api', 'unreachable');
    await expectState('status-database', 'unreachable');
    expect(screen.getByTestId('status-api')).toHaveTextContent('Injoignable');
    expect(screen.queryByText(/Version/)).not.toBeInTheDocument();
  });

  it('treats an answer that is not the API (e.g. a 404 page) as unreachable', async () => {
    serve({
      liveness: () => new Response('<!doctype html>', { status: 404 }),
      readiness: () => new Response('<!doctype html>', { status: 404 }),
    });
    renderPanel();
    await expectState('status-api', 'unreachable');
    await expectState('status-database', 'unreachable');
  });

  it('checks again on demand', async () => {
    fetchMock.mockRejectedValue(new TypeError('Failed to fetch'));
    renderPanel();
    await expectState('status-api', 'unreachable');

    serve({ liveness: () => json(HEALTHY), readiness: () => json(READY) });
    await userEvent.click(screen.getByRole('button', { name: 'Check again' }));

    await expectState('status-api', 'ok');
    await expectState('status-database', 'ok');
    expect(fetchMock).toHaveBeenCalledTimes(4);
  });
});
