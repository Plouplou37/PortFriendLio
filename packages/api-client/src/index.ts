import type { components } from './schema';

export { createApiClient, type ApiClient } from './client';
export type { components, operations, paths } from './schema';

/** The payload of GET /api/health and GET /api/health/ready. */
export type Health = components['schemas']['Health'];
