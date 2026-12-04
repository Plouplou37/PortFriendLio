import { describe, expect, it, vi } from 'vitest';

import { createApiClient } from './client';

const health = { status: 'ok', service: 'api', version: '0.1.0' };

function json(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

describe('createApiClient', () => {
  it('calls the health endpoint under /api and returns typed data', async () => {
    const fetchMock = vi.fn<(request: Request) => Promise<Response>>(() =>
      Promise.resolve(json(health)),
    );
    const client = createApiClient({ baseUrl: 'https://app.example.test', fetch: fetchMock });

    const { data, error } = await client.GET('/api/health');

    expect(error).toBeUndefined();
    expect(data).toEqual(health);
    expect(fetchMock).toHaveBeenCalledOnce();
    const request = fetchMock.mock.calls[0]![0];
    expect(request.method).toBe('GET');
    expect(request.url).toBe('https://app.example.test/api/health');
  });

  it('surfaces a 503 from the readiness probe as an error, not as data', async () => {
    const client = createApiClient({
      baseUrl: 'https://app.example.test',
      fetch: () => Promise.resolve(json({ ...health, status: 'unavailable' }, 503)),
    });

    const { data, error, response } = await client.GET('/api/health/ready');

    expect(response.status).toBe(503);
    expect(data).toBeUndefined();
    expect(error).toEqual({ ...health, status: 'unavailable' });
  });
});
