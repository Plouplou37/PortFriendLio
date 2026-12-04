# ADR-0025: Row-level security with three database roles

Status: Accepted
Date: 2026-12-04

## Context

The top risk is the **curious friend**: a signed-in member who changes an id to read another circle's data ([ADR-0020](0020-threat-model-and-authorization.md)). The first defence is the API's central, deny-by-default policy layer. ADR-0020 also promises a second net in the database: **PostgreSQL row-level security (RLS)**.

RLS is a filter the database adds to every query on a table, following rules we write, such as "only rows of circles this user belongs to". The query can ask for anything; the database only returns what the rules allow.

Three facts make that promise hard to keep:

- **Owners and superusers skip RLS.** In the walking skeleton, `api` and `worker` connect as the one user the Postgres container creates at start-up, which is both. RLS would be decorative.
- **The `api` applies migrations at start-up**, so the role that serves requests can also create, change and drop tables.
- **Some lookups happen before we know who is asking**: finding a session from its token, finding a user from an email to send a magic link, and showing an invitation preview. With a "no user, no rows" rule, these would return nothing.

## Options considered

- **No RLS, application checks only.** Simplest, but one forgotten check leaks data. ADR-0020 already rejected it.
- **RLS with the current single, owning role.** It looks protected but isn't, because the owner skips the rules.
- **One schema or database per circle.** Strong isolation, but people belong to several circles and a portfolio can be shared with several, and every migration would have to run many times.
- **RLS with separate roles**: one role owns the schema and is used only for migrations; the services use restricted roles that the rules always apply to.

To tell the database who is asking, we compared one database role per user (unmanageable), a setting that lasts for the whole connection (dangerous with a connection pool, because the next request on that connection inherits the previous user), and a setting that lasts **for one transaction only**.

## Decision

**Roles.** The Postgres container's bootstrap superuser is used **only by the container itself**, to initialise the database and create the roles. No service knows its password. Then there are three roles, each with its own secret, and each service receives only its own:

| Role | Used by | Rights |
|---|---|---|
| `pfl_migrator` | the one-shot `migrate` job | Owns the schema and every table. It is the only role that bypasses RLS: data migrations must see every row, and so must the narrow functions it owns (below). It never serves requests. |
| `pfl_api` | `api` | Subject to RLS: `NOBYPASSRLS`, owns nothing, no rights to change the schema, and only the table rights it needs. |
| `pfl_worker` | `worker` | Same restrictions as `pfl_api`, with its own table rights. |

**Rules on every table.** Every table holding user or circle data has RLS enabled **and forced** (`FORCE ROW LEVEL SECURITY`), so the rules apply even to a role that owns the table. Rules cover writes too: a request can't insert or move a row into a circle its user isn't in. Shared reference data that isn't about anyone, such as prices and exchange rates, has no RLS: the `api` can only read it, and the `worker` updates it.

**Who is asking.** Each request runs in a transaction that starts by setting `app.user_id` with `set_config('app.user_id', …, true)`. The final `true` makes the setting last for that transaction only, so a pooled connection can never carry one user's identity into the next request. The rules read this setting. **No setting means no rows**: the database denies by default, like the policy layer.

**The worker acts on behalf of a user.** Each job records the user it acts for, and the worker runs it under that user's identity. Work that concerns many users, such as the nightly recomputation of weights, runs once per user or portfolio, each time on behalf of its owner.

**Lookups before sign-in** go through a few **narrow `SECURITY DEFINER` functions** owned by `pfl_migrator`. Each one does exactly one thing, for example "given a token hash, return the session's user and expiry", and returns the minimum. They run with a fixed `search_path`, and only the service roles may call them. Each one is a deliberate opening in the wall, so they are few and reviewed like API routes.

**Migrations move out of the `api`.** A one-shot **`migrate`** job runs first, as `pfl_migrator`, and exits. `api` and `worker` start only after it succeeds. If it fails, nothing starts.

**Tests.** CI connects as `pfl_api` and checks that every user table returns no rows without a user, and none of circle B's rows as a member of circle A. Another test lists every table in the schema and fails the build if one holding user data lacks forced RLS and rules, just as a route missing from the authorization matrix does.

An analogy: in an office building, every door has its own badge reader. Even if the front desk waves the wrong person through, the doors to other teams' floors stay shut.

## Consequences

- ✅ Even a bug in the API or the worker can't return another circle's rows. The curious friend now hits two walls instead of one.
- ✅ A successful SQL injection is boxed in: no schema changes and no superuser powers.
- ✅ A failed migration stops the start-up before any service runs against a half-migrated database.
- ✅ Identities can't leak between requests that share a pooled connection.
- ➖ Every database access must run inside a transaction with the user set. Forgetting it returns empty results: safe, but confusing to debug.
- ➖ The rules mirror the policy layer in SQL. The two must evolve together, and both are tested.
- ➖ RLS adds work to queries (membership checks), so membership tables need good indexes. This is negligible at pilot scale.
- ➖ Jobs that concern several users must be split per user, which means more, smaller jobs.
- ➖ RLS trusts the `app.user_id` setting. Injected SQL could set it to someone else, so RLS guards against bugs, not injection; parameterized queries remain the defence there ([ADR-0003](0003-rust-backend-axum-sqlx.md)).
- ➖ The migrator bypasses RLS, so its secret goes to the `migrate` job only, and that job runs briefly and exits.
- ➖ One more Compose service, three role secrets instead of one, and more complex migrations, as ADR-0020 anticipated.
