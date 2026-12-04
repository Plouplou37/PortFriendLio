import type { Health, Readiness } from '@portfriendlio/api-client';
import { useQuery } from '@tanstack/react-query';

import { apiClient } from '@/shared/api';

/** The API answered, but not with a healthy payload. `status` is the HTTP status code. */
export class ApiRequestError extends Error {
  constructor(readonly status: number) {
    super(`The API answered with HTTP ${status}.`);
    this.name = 'ApiRequestError';
  }
}

const REFRESH_INTERVAL_MS = 30_000;

// Health checks report the state as it is right now: no retry that would hide an outage
// for a few seconds, and a fresh check every 30 seconds while the page is open.
const healthQueryOptions = {
  retry: false,
  staleTime: 0,
  refetchInterval: REFRESH_INTERVAL_MS,
} as const;

/** Liveness: GET /api/health. Rejects with ApiRequestError, or a TypeError when unreachable. */
export function useApiLiveness() {
  return useQuery({
    ...healthQueryOptions,
    queryKey: ['health', 'liveness'],
    queryFn: async ({ signal }): Promise<Health> => {
      const { data, response } = await apiClient.GET('/api/health', { signal });
      if (!data || data.status !== 'ok') throw new ApiRequestError(response.status);
      return data;
    },
  });
}

/** Readiness: GET /api/health/ready, which answers 503 when the database is unreachable. */
export function useApiReadiness() {
  return useQuery({
    ...healthQueryOptions,
    queryKey: ['health', 'readiness'],
    queryFn: async ({ signal }): Promise<Readiness> => {
      const { data, response } = await apiClient.GET('/api/health/ready', { signal });
      if (!data || data.status !== 'ready' || !response.ok)
        throw new ApiRequestError(response.status);
      return data;
    },
  });
}
