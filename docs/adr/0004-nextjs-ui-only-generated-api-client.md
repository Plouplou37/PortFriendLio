# ADR-0004: Next.js is UI only, with a generated API client

Status: Accepted
Date: 2026-12-01

## Context

The frontend is a mobile-first, installable web app (PWA) in French and English. Next.js can also talk to the database directly from the server, a common pattern in all-TypeScript projects. Here, though, the business rules live in a Rust API ([ADR-0003](0003-rust-backend-axum-sqlx.md)).

Two frontend rules apply:
1. **Everything sent to the browser is public**, so the frontend holds no secrets.
2. **The frontend is never trusted.** Anyone can call the API directly, bypassing the UI.

## Options considered

- **Full-stack Next.js** (UI + database access). Convenient in TS-only stacks, but here it would duplicate rules ("who may see whose portfolio") in two languages, and two copies of a rule eventually diverge into bugs or security holes.
- **Next.js as UI only, hand-written API types.** A clean boundary, but types would be copied by hand and drift from the API.
- **Next.js as UI only, with an API client generated from the API's OpenAPI description.**

## Decision

- **Next.js only renders screens.** It never touches the database and holds no business rules. Form validation in the UI exists for comfort, not security.
- **The Rust API is the single source of truth.** Every authorization check lives there.
- The API publishes an **OpenAPI** description. A **TypeScript client is generated** from it, so if a field changes in Rust, the frontend build fails wherever it's out of date.
- The browser and the API share **one origin** behind Caddy (`/` → web, `/api` → api). Session cookies are `HttpOnly`, `Secure` and `SameSite`.
- The frontend code is organised with **Feature-Sliced Design (FSD)**, which uses layers (`app`, `pages`, `widgets`, `features`, `entities`, `shared`) with one-way imports. The **Steiger** linter enforces this.

An analogy: Next.js is the dining room, the Rust API is the kitchen, and the generated client is a menu printed automatically from the kitchen's recipes.

## Consequences

- ✅ Each rule exists in exactly one place, in the API.
- ✅ Type safety across the Rust/TypeScript boundary without hand-copying.
- ✅ FSD keeps a growing UI navigable, and Steiger makes the structure checkable in CI.
- ➖ Next.js server features (direct DB access, server actions with business logic) are deliberately unused.
- ➖ A code-generation step sits in the build and in CI.
- ➖ FSD's folder names clash with Next.js's routing folders. We follow FSD's official Next.js layout, where route files re-export FSD pages.
