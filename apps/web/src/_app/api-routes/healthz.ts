/**
 * Liveness for the container healthcheck (docs/SERVICE_CONTRACTS.md, section 2): the
 * Node process is up and serving. No dependency checks: the status page shows those.
 */
export function getHealthz(): Response {
  return new Response('ok', {
    headers: { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store' },
  });
}
