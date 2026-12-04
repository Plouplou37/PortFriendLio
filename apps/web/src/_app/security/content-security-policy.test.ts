// @vitest-environment node
import { describe, expect, it } from 'vitest';

import { buildContentSecurityPolicy, createNonce } from './content-security-policy';

/** Parses "a x y; b z" into { a: ["x", "y"], b: ["z"] }. */
function parse(policy: string): Record<string, string[]> {
  return Object.fromEntries(
    policy.split('; ').map((directive) => {
      const [name, ...sources] = directive.split(' ');
      return [name!, sources];
    }),
  );
}

describe('createNonce', () => {
  it('encodes 128 random bits in base64', () => {
    const nonce = createNonce();
    expect(nonce).toMatch(/^[A-Za-z0-9+/]{22}==$/);
    expect(atob(nonce)).toHaveLength(16);
  });

  it('is different every time', () => {
    const nonces = new Set(Array.from({ length: 100 }, createNonce));
    expect(nonces.size).toBe(100);
  });
});

describe('buildContentSecurityPolicy', () => {
  const production = parse(buildContentSecurityPolicy({ nonce: 'abc', isDevelopment: false }));
  const development = parse(buildContentSecurityPolicy({ nonce: 'abc', isDevelopment: true }));

  it('runs only nonced scripts and the scripts they load', () => {
    expect(production['script-src']).toEqual(["'self'", "'nonce-abc'", "'strict-dynamic'"]);
  });

  it('never allows inline code or eval in production', () => {
    const policy = buildContentSecurityPolicy({ nonce: 'abc', isDevelopment: false });
    expect(policy).not.toContain('unsafe-inline');
    expect(policy).not.toContain('unsafe-eval');
    expect(production['style-src']).toEqual(["'self'", "'nonce-abc'"]);
  });

  it('allows eval and inline styles in development only', () => {
    expect(development['script-src']).toContain("'unsafe-eval'");
    // A nonce would make browsers ignore 'unsafe-inline', so development drops it.
    expect(development['style-src']).toEqual(["'self'", "'unsafe-inline'"]);
  });

  it('locks down plugins, base URLs, framing and form targets', () => {
    expect(production).toMatchObject({
      'default-src': ["'self'"],
      'object-src': ["'none'"],
      'base-uri': ["'none'"],
      'form-action': ["'self'"],
      'frame-ancestors': ["'none'"],
    });
  });

  it('only talks to its own origin', () => {
    for (const directive of ['connect-src', 'font-src', 'manifest-src', 'worker-src']) {
      expect(production[directive], directive).toEqual(["'self'"]);
    }
  });

  it('does not upgrade requests, which would break plain-http localhost', () => {
    expect(production).not.toHaveProperty('upgrade-insecure-requests');
  });
});
