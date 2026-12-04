# syntax=docker/dockerfile:1
#
# The PortFriendLio web app: the Next.js standalone server on port 3000.
#
#   docker build -f apps/web/Dockerfile .        (the context is the repository root)
#
# Runtime contract (docs/SERVICE_CONTRACTS.md): any uid (Compose uses 10001), a read-only
# root filesystem with only /tmp writable, no capabilities, GET /healthz for liveness.
# Apps/web/Dockerfile.dockerignore keeps the build context to the web workspace only.

# Node 22 LTS, pinned by version and digest (multi-platform index).
ARG NODE_IMAGE=node:22.23.5-alpine3.24@sha256:1314fb30ec37592d5845e5a160d522c0e680972aa534549940b8d73bde88481a

# ── Dependencies ─────────────────────────────────────────────────────────────
FROM ${NODE_IMAGE} AS deps
ENV COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
    NEXT_TELEMETRY_DISABLED=1
# pnpm comes from "packageManager" in package.json, through Corepack.
RUN corepack enable
WORKDIR /repo

# Download every package from the lockfile alone, so this layer is only rebuilt when the
# lockfile changes. The store lives in a BuildKit cache mount, never in an image layer.
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml .npmrc ./
RUN --mount=type=cache,id=pnpm-store,target=/pnpm/store \
    pnpm fetch --frozen-lockfile --store-dir /pnpm/store

# ── Build ────────────────────────────────────────────────────────────────────
FROM deps AS build
COPY apps/web ./apps/web
COPY packages ./packages
RUN --mount=type=cache,id=pnpm-store,target=/pnpm/store \
    pnpm install --offline --frozen-lockfile --store-dir /pnpm/store
RUN pnpm --filter web build

# ── Runtime ──────────────────────────────────────────────────────────────────
FROM ${NODE_IMAGE} AS runtime

# The server needs only `node`: drop npm, npx, Corepack and Yarn, which the app never
# runs and which would only add code (and scanner findings) to the image.
RUN rm -rf /usr/local/lib/node_modules /opt/yarn-* \
      /usr/local/bin/npm /usr/local/bin/npx /usr/local/bin/corepack \
      /usr/local/bin/yarn /usr/local/bin/yarnpkg

ENV NODE_ENV=production \
    NEXT_TELEMETRY_DISABLED=1 \
    PORT=3000 \
    HOSTNAME=0.0.0.0
WORKDIR /app

# Owned by root and read-only for the app's user: the server can't modify its own code.
# The standalone output holds server.js and only the node_modules it traced as needed.
COPY --from=build /repo/apps/web/.next/standalone ./
COPY --from=build /repo/apps/web/.next/static ./apps/web/.next/static
COPY --from=build /repo/apps/web/public ./apps/web/public

USER node
EXPOSE 3000

HEALTHCHECK --interval=10s --timeout=3s --start-period=15s --retries=3 \
  CMD ["node", "-e", "fetch('http://127.0.0.1:3000/healthz',{signal:AbortSignal.timeout(2000)}).then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"]

CMD ["node", "apps/web/server.js"]
