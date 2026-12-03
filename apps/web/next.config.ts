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

  // The container runs with a read-only root filesystem, and the image optimizer
  // writes its cache to .next/cache. Images are served as-is until an optimizer
  // with an explicit cache location is worth it.
  images: { unoptimized: true },
};

export default withSerwist(withNextIntl(nextConfig));
