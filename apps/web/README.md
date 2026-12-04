# web: the PortFriendLio front end

The Next.js app that renders every PortFriendLio screen. It holds **no business rules** and does **no money maths**: it displays what the Rust API computes, through a client generated from the API's OpenAPI description ([ADR 0004](../../docs/adr/0004-nextjs-ui-only-generated-api-client.md), [ADR 0008](../../docs/adr/0008-exact-decimal-money.md)).

| Landing, phone (light and dark)                                                                  | Status page, phone                                                                             |
| ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------- |
| ![The landing page on a phone, in the light and dark themes](docs/screenshots/landing-phone.png) | ![The status page on a phone, in the light and dark themes](docs/screenshots/status-phone.png) |

**Stack:** Next.js 16 (App Router, Turbopack, standalone output), React 19, TypeScript (strict), Tailwind CSS 4 with shadcn/ui primitives, next-intl, next-themes, TanStack Query, Serwist (service worker), Vitest and Testing Library, Playwright.

## Scripts

Run them from the repository root with `pnpm <script>` (all workspaces) or `pnpm --filter web <script>`.

| Script      | What it does                                                                                                                                                                   |
| ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `dev`       | Development server on http://localhost:3000. The service worker stays off.                                                                                                     |
| `build`     | Production build (`.next/standalone` for the container).                                                                                                                       |
| `start`     | Serves the production build. Next.js warns that standalone builds are meant for `node server.js`, which is what the container runs; `next start` still works for local checks. |
| `lint`      | ESLint (type-aware, strict accessibility, security bans), Prettier, and [Steiger](https://github.com/feature-sliced/steiger) for the FSD structure.                            |
| `typecheck` | Route types (`next typegen`), then `tsc` for the app and for the service worker.                                                                                               |
| `test`      | Unit and component tests (Vitest, jsdom).                                                                                                                                      |
| `e2e`       | Playwright on desktop Chrome and a Pixel 7. Targets `BASE_URL`, by default the full stack at https://localhost:8443.                                                           |
| `format`    | Prettier, writing changes.                                                                                                                                                     |
| `icons`     | Renders the PNG app icons from `app/icon.svg`.                                                                                                                                 |

End-to-end tests against a local production build, without the rest of the stack:

```sh
pnpm exec playwright install chromium    # once
pnpm build && pnpm --filter web start    # in one terminal
BASE_URL=http://localhost:3000 pnpm e2e  # in another
```

Without the API, the status page reports it as unreachable, and the test expects exactly that: it asks the server directly and compares.

## Layout: Feature-Sliced Design

The code follows [Feature-Sliced Design](https://feature-sliced.design): layers, where a module may only import from the layers **below** it, and slices, which only talk to each other through their `index.ts`.

```
app/                    Next.js routes only: each file re-exports from src/ (no logic here)
proxy.ts                Per-request CSP nonce, then next-intl's locale routing
service-worker/sw.ts    The service worker (its own tsconfig: web worker types)
messages/               Translations: fr.json (reference) and en.json
src/
  _app/                 App layer: document layouts, providers, CSP, health route, manifest, global styles
  _pages/               One slice per screen: landing, status, not-found
  widgets/              Large blocks assembled from features: site-header, site-footer
  features/             User actions: switch-locale, toggle-theme
  entities/             Business objects: trade (TradeCard)
  shared/               No business knowledge: ui kit, i18n setup, API client, formatting, test helpers
```

`_app` and `_pages` carry an underscore so Next.js doesn't mistake them for its own `app` and `pages` routers, as the [FSD guide for Next.js](https://feature-sliced.design/docs/guides/tech/with-nextjs) suggests. Steiger understands the prefix, except for its layer-name typo check, which is turned off in `steiger.config.ts` for that reason.

## Security

- **Content Security Policy with a per-request nonce** (`src/_app/security/content-security-policy.ts`, applied by `proxy.ts`): only scripts carrying the nonce run, plus what they load (`'strict-dynamic'`). No `'unsafe-inline'` and no `'unsafe-eval'` in production. Every page is rendered per request, because a static page can't carry a fresh nonce. The other security headers (HSTS, `nosniff`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy`) come from Caddy ([service contracts](../../docs/SERVICE_CONTRACTS.md)).
- **One nonce per document.** After a client-side navigation the page's policy is still the first one, so client code reuses the nonce the document was loaded with (`app-providers.tsx`). The theme menu is non-modal for the same reason: a modal menu injects an un-nonced `<style>`. The end-to-end tests fail on any CSP violation.
- **No raw HTML.** ESLint forbids `dangerouslySetInnerHTML` and `innerHTML`; React escapes everything else.
- **Same-origin API.** The browser calls `/api/...` on its own origin (Caddy routes it to the Rust API), so no API URL or secret ships in the bundle, cookies stay first-party and no CORS is needed.
- **Nothing private at rest in the browser.** The service worker never caches pages or API responses, only hashed build assets, fonts and images (`service-worker/sw.ts`).
- **Fonts are self-hosted**: visitors' browsers never contact a font CDN.
- **Hardened container** (`Dockerfile`): runs as any non-root uid on a read-only filesystem. Its build context is an allow-list (`Dockerfile.dockerignore`), so secrets and other services never enter the build. The runtime image holds Node and the traced server only: no npm, no Corepack, no image-processing native code.

## Internationalization

- French is the default and the reference language; English is for visitors ([ADR 0014](../../docs/adr/0014-i18n-and-theming.md)). Every URL starts with its locale (`/fr/...`, `/en/...`), and `/` redirects according to the browser's language.
- Messages live in `messages/<locale>.json`, grouped by screen or component (`Landing.title`, `Status.state.ok`). French typography: `’` apostrophes, `« »` quotes, no-break spaces where French requires them.
- Translations are typed (`global.d.ts`): an unknown key is a compile error. `src/shared/i18n/messages.test.ts` checks that every locale has the same keys and the same ICU arguments as French.
- Numbers, amounts and percentages go through `src/shared/lib/format` (`Intl.NumberFormat` on the API's **decimal strings**, never on JavaScript numbers).

## Theming

- The "wood & river" tokens from [BRAND.md](../../docs/BRAND.md) live in `src/_app/styles/globals.css`, mapped to the shadcn/ui semantic names (`--primary`, `--muted-foreground`, ...). Components only use the semantic tokens.
- Light, dark, or the device's setting (the default), applied before the first paint by next-themes.
- `src/_app/styles/tokens.test.ts` computes the WCAG contrast of every text and background pair in both themes and fails under 4.5:1.
- **Rule B2: green and red mean performance, nothing else.** `--gain` and `--loss` are only used by `<Change>` (`src/shared/ui/change.tsx`), which always adds an arrow, a sign and a spoken direction. ESLint rejects the gain and loss colour classes anywhere else. Health states and destructive actions use the primary and wood colours instead.
- Fredoka for headings, Inter for text and every number. Numeric UI uses `tabular-nums` so figures line up.

## API client

`@portfriendlio/api-client` (`packages/api-client`) wraps `openapi-fetch` with types generated from `openapi.json`. The generated `src/schema.ts` is **committed**, so the app builds without a running API, and changes to the contract show up in code review. Its `lint` script regenerates it and fails if the committed file is stale. Today `openapi.json` is a hand-written snapshot of the health endpoints; it will be replaced by the specification the Rust API generates.

## Service worker and PWA

The app is installable (`/manifest.webmanifest`, icons in `public/icons/`). The service worker is built by Serwist at `next build` time, served at `/serwist/sw.js` and registered in production only. The current icon is a "PF" monogram placeholder; Lio's head replaces it once the final artwork exists.
