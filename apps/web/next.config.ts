import path from 'node:path';

import { withSerwist } from '@serwist/turbopack';
import type { NextConfig } from 'next';
import createNextIntlPlugin from 'next-intl/plugin';

// The monorepo root: Turbopack and output tracing must see the workspace packages
// (packages/*) so the standalone bundle contains them.
const monorepoRoot = path.join(import.meta.dirname, '..', '..');

const withNextIntl = createNextIntlPlugin('./src/shared/i18n/request.ts');

const nextConfig: NextConfig = {
  // A self-contained server (server.js + traced node_modules) for the container image.
  output: 'standalone',
  outputFileTracingRoot: monorepoRoot,
  turbopack: { root: monorepoRoot },

  // Workspace packages ship TypeScript sources and are compiled by Next.
  transpilePackages: ['@portfriendlio/api-client'],

  poweredByHeader: false,
  reactStrictMode: true,

  // `next dev` would otherwise write an AGENTS.md into the app folder; the repository
  // keeps its own contributor docs.
  agentRules: false,
  experimental: { agentUpgrade: false },

  // The container runs with a read-only root filesystem, and the image optimizer
  // writes its cache to .next/cache. Images are served as-is until an optimizer
  // with an explicit cache location is worth it.
  images: { unoptimized: true },
  // With the optimizer off, sharp and its native libvips are dead weight: keep that
  // image-parsing code (18 MB) out of the standalone bundle and the container.
  outputFileTracingExcludes: {
    '*': ['../../node_modules/.pnpm/sharp@*/**', '../../node_modules/.pnpm/@img+*/**'],
  },
};

export default withSerwist(withNextIntl(nextConfig));
