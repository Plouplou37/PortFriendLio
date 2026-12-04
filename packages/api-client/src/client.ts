import createClient, { type Client, type ClientOptions } from 'openapi-fetch';

import type { paths } from './schema';

export type ApiClient = Client<paths>;

/**
 * Creates a typed client for the PortFriendLio API.
 *
 * In the browser, leave `baseUrl` empty: the API is served from the same origin under
 * /api (Caddy routes it), so requests carry the session cookie and need no CORS.
 * Server-side code passes the internal URL (API_INTERNAL_URL).
 */
export function createApiClient(options: ClientOptions = {}): ApiClient {
  return createClient<paths>(options);
}
