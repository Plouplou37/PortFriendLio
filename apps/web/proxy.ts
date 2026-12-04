import { NextResponse, type NextRequest } from 'next/server';
import createMiddleware from 'next-intl/middleware';

import {
  buildContentSecurityPolicy,
  createNonce,
  NONCE_HEADER,
} from '@/_app/security/content-security-policy';
import { routing } from '@/shared/i18n/routing';

const handleI18nRouting = createMiddleware(routing);

/** A path whose last segment has an extension: /icon.svg, /manifest.webmanifest, ... */
const FILE_PATH = /\.[^/]+$/;

/**
 * Runs before every page request:
 * 1. Creates this response's CSP nonce. Next.js reads the policy from the request
 *    header to stamp its own scripts, and the layout reads the nonce for next-themes.
 * 2. Lets next-intl redirect "/" to the visitor's language and serve /fr/... and /en/....
 *    Files (icons, the manifest) skip that step but still get the policy.
 */
export default function proxy(request: NextRequest): NextResponse {
  const nonce = createNonce();
  const policy = buildContentSecurityPolicy({
    nonce,
    isDevelopment: process.env.NODE_ENV === 'development',
  });

  // next-intl forwards the request headers to the page (NextResponse.next/rewrite), so
  // setting them here, before it runs, is enough.
  request.headers.set(NONCE_HEADER, nonce);
  request.headers.set('Content-Security-Policy', policy);

  const response = FILE_PATH.test(request.nextUrl.pathname)
    ? NextResponse.next({ request: { headers: request.headers } })
    : handleI18nRouting(request);

  response.headers.set('Content-Security-Policy', policy);
  return response;
}

export const config = {
  // Everything except the API (Caddy routes it to the Rust service in production),
  // the healthcheck, the service worker and Next.js build assets.
  matcher: '/((?!api|healthz|serwist|_next).*)',
};
