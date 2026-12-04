//! The authorization matrix (ADR-0020): every route × every role, with the expected
//! status written out by hand.
//!
//! Roles, from the fixture in `common/mod.rs`:
//!
//! | Role | Who | Circle Alpha (the target) |
//! |---|---|---|
//! | anonymous | no cookie | – |
//! | non-member | Bob, admin of another circle (Bravo) | outsider: `404`, never `403` |
//! | member | Carol | member |
//! | admin | Alice | admin |
//!
//! A route of the OpenAPI document missing here fails the build
//! (`every_documented_route_is_in_the_matrix`), and so does a row for a route that no
//! longer exists.
//!
//! **Pending rows** are part of the contract but not built yet. Their expectations are
//! the target behaviour. Until a row is implemented, the test checks what already holds:
//! `401` where the policy's extractor is in place, `501 not_implemented` everywhere else.
//! Implementing a route makes it answer something else than 501, which fails this test
//! until its row is switched to `Implemented`: the full expectations then apply.

#![allow(clippy::unwrap_used)]

mod common;

use std::collections::BTreeSet;

use common::{Call, World};
use http::Method;
use sqlx::PgPool;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Implemented,
    Pending,
}
use State::{Implemented, Pending};

/// One row: a route, how to call it, and the status for anonymous, non-member, member,
/// admin.
struct Row {
    method: Method,
    /// OpenAPI path template, e.g. `/api/circles/{id}`.
    path: &'static str,
    /// Placeholders filled from the fixture: `{alpha}`, `{erin}`, `{invite}`, `{frank}`,
    /// `{gina}`, `{spare}` (the caller's own spare session), `{invite_token}`, and
    /// `{unknown_token}` (well-formed, matches nothing).
    uri: &'static str,
    body: Option<&'static str>,
    expect: [u16; 4],
    state: State,
}

const fn row(
    method: Method,
    path: &'static str,
    uri: &'static str,
    body: Option<&'static str>,
    expect: [u16; 4],
    state: State,
) -> Row {
    Row {
        method,
        path,
        uri,
        body,
        expect,
        state,
    }
}

const ROLES: [&str; 4] = ["anonymous", "non-member", "member", "admin"];

/// Rows run in this order against one fixture: the ones that end sessions come last.
#[rustfmt::skip]
fn matrix() -> Vec<Row> {
    use Method as M;
    // A well-formed token that matches nothing.
    let token = Some(r#"{"token":"{unknown_token}"}"#);
    let code = Some(r#"{"code":"000000"}"#);
    // A WebAuthn ceremony that was never started.
    let login = Some(r#"{"challenge_id":"00000000-0000-4000-8000-000000000000","credential":{}}"#);
    let registration =
        Some(r#"{"challenge_id":"00000000-0000-4000-8000-000000000000","name":"Phone","credential":{}}"#);
    vec![
        // Health: public.
        row(M::GET,    "/api/health",                                 "/api/health",                                 None,  [200, 200, 200, 200], Implemented),
        row(M::GET,    "/api/health/ready",                           "/api/health/ready",                           None,  [200, 200, 200, 200], Implemented),
        // Account.
        row(M::GET,    "/api/me",                                     "/api/me",                                     None,  [401, 200, 200, 200], Implemented),
        row(M::GET,    "/api/sessions",                               "/api/sessions",                               None,  [401, 200, 200, 200], Implemented),
        // Sign-in: public first steps; a wrong token or code is refused.
        row(M::POST,   "/api/auth/magic-link",                        "/api/auth/magic-link",
            Some(r#"{"email":"someone@example.test","locale":"fr"}"#),                                          [202, 202, 202, 202], Pending),
        row(M::POST,   "/api/auth/magic-link/verify",                 "/api/auth/magic-link/verify",                 token, [400, 400, 400, 400], Pending),
        row(M::POST,   "/api/auth/enroll",                            "/api/auth/enroll",                            token, [400, 400, 400, 400], Pending),
        // Signed-in callers may step up with a TOTP code.
        row(M::POST,   "/api/auth/totp/verify",                       "/api/auth/totp/verify",                       code,  [401, 400, 400, 400], Pending),
        // Only a session waiting for its second factor may use a recovery code.
        row(M::POST,   "/api/auth/recovery/verify",                   "/api/auth/recovery/verify",
            Some(r#"{"code":"7KQ2-M9XD-4TPA"}"#),                                                               [401, 401, 401, 401], Pending),
        row(M::POST,   "/api/auth/passkey/login/options",             "/api/auth/passkey/login/options",             None,  [200, 200, 200, 200], Pending),
        row(M::POST,   "/api/auth/passkey/login/verify",              "/api/auth/passkey/login/verify",              login, [400, 400, 400, 400], Pending),
        // The fixture's sessions signed in moments ago: recent enough for sensitive actions.
        row(M::POST,   "/api/auth/passkey/register/options",          "/api/auth/passkey/register/options",          None,  [401, 200, 200, 200], Pending),
        row(M::POST,   "/api/auth/passkey/register/verify",           "/api/auth/passkey/register/verify",           registration, [401, 400, 400, 400], Pending),
        row(M::POST,   "/api/auth/totp/enroll",                       "/api/auth/totp/enroll",                       None,  [401, 200, 200, 200], Pending),
        // Nothing to confirm: no authenticator app is waiting.
        row(M::POST,   "/api/auth/totp/confirm",                      "/api/auth/totp/confirm",                      code,  [401, 409, 409, 409], Pending),
        row(M::POST,   "/api/auth/recovery-codes",                    "/api/auth/recovery-codes",                    None,  [401, 200, 200, 200], Pending),
        // Invite links, before sign-in.
        row(M::POST,   "/api/invites/preview",                        "/api/invites/preview",
            Some(r#"{"token":"{invite_token}"}"#),                                                              [200, 200, 200, 200], Pending),
        row(M::POST,   "/api/invites/join-requests",                  "/api/invites/join-requests",
            Some(r#"{"token":"{invite_token}","email":"hana@example.test","display_name":"Hana","locale":"en"}"#), [202, 202, 202, 202], Pending),
        // Circles: outsiders get 404, members lacking the role 403.
        row(M::GET,    "/api/circles",                                "/api/circles",                                None,  [401, 200, 200, 200], Pending),
        row(M::POST,   "/api/circles",                                "/api/circles",       Some(r#"{"name":"Delta"}"#),  [401, 201, 201, 201], Pending),
        row(M::GET,    "/api/circles/{id}",                           "/api/circles/{alpha}",                        None,  [401, 404, 200, 200], Pending),
        row(M::GET,    "/api/circles/{id}/members",                   "/api/circles/{alpha}/members",                None,  [401, 404, 200, 200], Pending),
        row(M::GET,    "/api/circles/{id}/invites",                   "/api/circles/{alpha}/invites",                None,  [401, 404, 403, 200], Pending),
        row(M::GET,    "/api/circles/{id}/join-requests",             "/api/circles/{alpha}/join-requests",          None,  [401, 404, 403, 200], Pending),
        row(M::POST,   "/api/circles/{id}/join-requests/{request_id}/approve",
                       "/api/circles/{alpha}/join-requests/{frank}/approve",                                    None,  [401, 404, 403, 200], Pending),
        row(M::POST,   "/api/circles/{id}/join-requests/{request_id}/reject",
                       "/api/circles/{alpha}/join-requests/{gina}/reject",                                      None,  [401, 404, 403, 200], Pending),
        // Carol (member) may not remove Erin; Alice (admin) may.
        row(M::DELETE, "/api/circles/{id}/members/{user_id}",         "/api/circles/{alpha}/members/{erin}",         None,  [401, 404, 403, 204], Pending),
        row(M::POST,   "/api/circles/{id}/invites",                   "/api/circles/{alpha}/invites",                None,  [401, 404, 403, 201], Pending),
        row(M::DELETE, "/api/circles/{id}/invites/{invite_id}",       "/api/circles/{alpha}/invites/{invite}",       None,  [401, 404, 403, 204], Pending),
        // Ending sessions, last: each caller ends its own spare session, then the others, then signs out.
        row(M::DELETE, "/api/sessions/{id}",                          "/api/sessions/{spare}",                       None,  [401, 204, 204, 204], Implemented),
        row(M::POST,   "/api/sessions/revoke-all",                    "/api/sessions/revoke-all",                    None,  [401, 200, 200, 200], Implemented),
        row(M::POST,   "/api/auth/logout",                            "/api/auth/logout",                            None,  [204, 204, 204, 204], Implemented),
    ]
}

#[test]
fn every_documented_route_is_in_the_matrix() {
    let document = pfl_api::openapi::document();
    let mut documented = BTreeSet::new();
    let mut secured = BTreeSet::new();
    for (path, item) in &document.paths.paths {
        for (method, operation) in [
            ("GET", &item.get),
            ("POST", &item.post),
            ("PUT", &item.put),
            ("PATCH", &item.patch),
            ("DELETE", &item.delete),
        ] {
            if let Some(operation) = operation {
                documented.insert((method.to_owned(), path.clone()));
                if operation.security.as_ref().is_some_and(|s| !s.is_empty()) {
                    secured.insert((method.to_owned(), path.clone()));
                }
            }
        }
    }
    let rows = matrix();
    let listed: BTreeSet<(String, String)> = rows
        .iter()
        .map(|row| (row.method.to_string(), row.path.to_owned()))
        .collect();
    assert_eq!(listed.len(), rows.len(), "a route is listed twice");
    assert_eq!(
        documented.difference(&listed).collect::<Vec<_>>(),
        Vec::<&(String, String)>::new(),
        "documented routes missing from the matrix"
    );
    assert_eq!(
        listed.difference(&documented).collect::<Vec<_>>(),
        Vec::<&(String, String)>::new(),
        "matrix rows for routes that don't exist"
    );

    // The document's security requirement and the anonymous column agree.
    for row in &rows {
        let key = (row.method.to_string(), row.path.to_owned());
        assert_eq!(
            secured.contains(&key),
            row.expect[0] == 401,
            "{} {}: session_cookie requirement vs anonymous expectation",
            row.method,
            row.path
        );
    }
}

#[sqlx::test(migrations = false)]
async fn every_route_answers_every_role_as_specified(pool: PgPool) {
    let world = World::new(pool).await;
    let callers = [
        None,
        Some(&world.bob),
        Some(&world.carol),
        Some(&world.alice),
    ];
    let mut failures = Vec::new();
    let mut pending = 0;

    for row in matrix() {
        if row.state == Pending {
            pending += 1;
        }
        for (role, (caller, target)) in callers.iter().zip(row.expect).enumerate() {
            let fill = |text: &str| {
                text.replace("{alpha}", &world.alpha.to_string())
                    .replace("{erin}", &world.erin.id.to_string())
                    .replace("{invite}", &world.alpha_invite.to_string())
                    .replace("{frank}", &world.frank_request.to_string())
                    .replace("{gina}", &world.gina_request.to_string())
                    .replace("{invite_token}", &world.alpha_invite_token)
                    .replace("{unknown_token}", &"A".repeat(43))
                    .replace(
                        "{spare}",
                        &caller
                            .map_or_else(|| world.alice.spare_session, |c| c.spare_session)
                            .to_string(),
                    )
            };
            let mut call = Call::new(row.method.clone(), fill(row.uri));
            if let Some(caller) = caller {
                call = call.session(&caller.token);
            }
            if let Some(body) = row.body {
                call = call.json(serde_json::from_str(&fill(body)).unwrap());
            }
            let actual = call.send(&world.state).await.status().as_u16();
            let expected = match row.state {
                Implemented => target,
                // The policy's extractor already answers 401; the handler answers 501.
                Pending if target == 401 => 401,
                Pending => 501,
            };
            if actual != expected {
                failures.push(format!(
                    "{} {} as {}: expected {expected}, got {actual}{}",
                    row.method,
                    row.uri,
                    ROLES[role],
                    if row.state == Pending && actual != 501 && expected == 501 {
                        " (implemented? switch the row to Implemented)"
                    } else {
                        ""
                    }
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "authorization matrix:\n{}",
        failures.join("\n")
    );
    // Keeps the count of unbuilt routes visible in the test output.
    println!("authorization matrix: {pending} route(s) pending");
}
