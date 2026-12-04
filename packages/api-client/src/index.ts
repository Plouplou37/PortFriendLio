import type { components } from './schema';

export { createApiClient, type ApiClient } from './client';
export type { components, operations, paths } from './schema';

/** The payload of GET /api/health (liveness). */
export type Health = components['schemas']['Health'];

/** The payload of GET /api/health/ready (readiness), with a 200 or a 503. */
export type Readiness = components['schemas']['Readiness'];

/** The body of every API error: `{"error":"<code>"}`. */
export type ErrorBody = components['schemas']['ErrorBody'];
