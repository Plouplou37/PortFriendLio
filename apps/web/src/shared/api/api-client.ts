import { createApiClient } from '@portfriendlio/api-client';

/**
 * The browser's client for the PortFriendLio API.
 *
 * It calls the same origin under /api: Caddy routes those requests to the Rust API, so
 * the session cookie travels with them and no secret or API URL ships in the bundle.
 */
export const apiClient = createApiClient();
