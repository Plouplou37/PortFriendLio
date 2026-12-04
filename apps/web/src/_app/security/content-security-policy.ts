/*
 * The Content Security Policy for HTML pages (docs/THREAT_MODEL.md, web).
 *
 * A strict, nonce-based policy: a script runs only if it carries this request's nonce or
 * was loaded by one that does ('strict-dynamic'). An injected <script>, inline event
 * handler or javascript: URL never runs. proxy.ts sets it on every page response, and
 * Next.js reads the nonce back from the request header to stamp its own scripts.
 *
 * Caddy adds the other security headers (HSTS, nosniff, Referrer-Policy, ...) and the
 * stricter policy of /api responses (docs/SERVICE_CONTRACTS.md, section 4).
 */

/** Request header carrying the nonce from proxy.ts to the layout (next-themes needs it). */
export const NONCE_HEADER = 'x-nonce';

/** 128 random bits, base64-encoded: unguessable, and fresh for every response. */
export function createNonce(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return btoa(String.fromCharCode(...bytes));
}

export interface ContentSecurityPolicyOptions {
  nonce: string;
  /** `next dev` needs eval (React's error overlays) and inline styles (the dev tools). */
  isDevelopment: boolean;
}

export function buildContentSecurityPolicy({
  nonce,
  isDevelopment,
}: ContentSecurityPolicyOptions): string {
  const directives: Record<string, string[]> = {
    'default-src': ["'self'"],
    'script-src': [
      "'self'",
      `'nonce-${nonce}'`,
      "'strict-dynamic'",
      ...(isDevelopment ? ["'unsafe-eval'"] : []),
    ],
    // A nonce disables 'unsafe-inline' in browsers, so development uses one or the other.
    'style-src': ["'self'", isDevelopment ? "'unsafe-inline'" : `'nonce-${nonce}'`],
    'img-src': ["'self'", 'blob:', 'data:'],
    'font-src': ["'self'"],
    // Same origin only: the API is reached through /api, never on another host.
    'connect-src': ["'self'"],
    'manifest-src': ["'self'"],
    'worker-src': ["'self'"],
    'object-src': ["'none'"],
    'base-uri': ["'none'"],
    'form-action': ["'self'"],
    'frame-ancestors': ["'none'"],
    // No upgrade-insecure-requests: HSTS comes from Caddy, and the directive would break
    // plain-http localhost (`next start`, the Playwright runs against it).
  };

  return Object.entries(directives)
    .map(([directive, sources]) => `${directive} ${sources.join(' ')}`)
    .join('; ');
}
