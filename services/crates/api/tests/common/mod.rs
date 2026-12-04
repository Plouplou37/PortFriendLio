//! Shared by the api's integration tests: a request helper that behaves like a browser
//! on the app's origin, and a fixed world of people, circles and sessions.
//!
//! ```text
//! circle Alpha: alice (admin), carol (member), erin (member)
//! circle Bravo: bob (admin)                       → bob is "another circle's user"
//! frank and gina asked to join Alpha (verified, pending)
//! ```
//!
//! Fixtures are written through the superuser pool, so they never depend on the code or
//! the policies under test. Sessions are created with known tokens.

#![allow(
    dead_code,
    clippy::unwrap_used,
    reason = "shared by several test binaries, each using part of it"
)]

use axum::body::Body;
use axum::response::Response;
use http::{Method, Request};
use http_body_util::BodyExt as _;
use pfl_api::session::{SESSION_COOKIE, Token};
use pfl_api::{AppState, PublicOrigin, router};
use pfl_db::testing::TestDb;
use sqlx::PgPool;
use tower::ServiceExt as _;
use uuid::Uuid;

/// The origin the test app believes it is served from.
pub const ORIGIN: &str = "https://app.example.test";

pub fn state(db: PgPool) -> AppState {
    AppState {
        db,
        origin: PublicOrigin::from_uri(&http::Uri::from_static(ORIGIN)).unwrap(),
    }
}

/// A request as the web app sends it: `Origin` on anything but GET, the session cookie
/// when given, a JSON body when given.
pub struct Call<'a> {
    pub method: Method,
    pub uri: String,
    pub cookie: Option<&'a str>,
    pub body: Option<serde_json::Value>,
    pub origin: Option<&'a str>,
}

impl<'a> Call<'a> {
    pub fn new(method: Method, uri: impl Into<String>) -> Self {
        let origin = (method != Method::GET).then_some(ORIGIN);
        Self {
            method,
            uri: uri.into(),
            cookie: None,
            body: None,
            origin,
        }
    }

    pub fn get(uri: impl Into<String>) -> Self {
        Self::new(Method::GET, uri)
    }

    pub fn post(uri: impl Into<String>) -> Self {
        Self::new(Method::POST, uri)
    }

    pub fn delete(uri: impl Into<String>) -> Self {
        Self::new(Method::DELETE, uri)
    }

    pub fn session(mut self, token: &'a str) -> Self {
        self.cookie = Some(token);
        self
    }

    pub fn json(mut self, body: serde_json::Value) -> Self {
        self.body = Some(body);
        self
    }

    pub fn origin(mut self, origin: Option<&'a str>) -> Self {
        self.origin = origin;
        self
    }

    pub async fn send(self, state: &AppState) -> Response {
        let mut request = Request::builder().method(self.method).uri(self.uri);
        if let Some(origin) = self.origin {
            request = request.header("origin", origin);
        }
        if let Some(token) = self.cookie {
            request = request.header("cookie", format!("{SESSION_COOKIE}={token}"));
        }
        let request = match self.body {
            Some(body) => request
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        router(state.clone()).oneshot(request).await.unwrap()
    }
}

pub async fn json(response: Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    if bytes.is_empty() {
        return serde_json::Value::Null;
    }
    serde_json::from_slice(&bytes).unwrap()
}

pub fn set_cookie(response: &Response) -> Option<String> {
    response
        .headers()
        .get("set-cookie")
        .map(|value| value.to_str().unwrap().to_owned())
}

/// A person with an account, and one active session (`token`) plus a spare one.
#[derive(Debug, Clone)]
pub struct Person {
    pub id: Uuid,
    pub token: String,
    pub session: Uuid,
    pub spare_session: Uuid,
}

pub struct World {
    pub db: TestDb,
    pub state: AppState,
    pub alice: Person,
    pub bob: Person,
    pub carol: Person,
    pub erin: Person,
    pub alpha: Uuid,
    pub bravo: Uuid,
    pub alpha_invite: Uuid,
    pub alpha_invite_token: String,
    pub frank_request: Uuid,
    pub gina_request: Uuid,
}

impl World {
    pub async fn new(pool: PgPool) -> Self {
        let db = TestDb::new(pool).await;
        let admin = db.admin.clone();
        let alice = person(&admin, "Alice").await;
        let bob = person(&admin, "Bob").await;
        let carol = person(&admin, "Carol").await;
        let erin = person(&admin, "Erin").await;
        let alpha = circle(&admin, "Alpha", alice.id).await;
        let bravo = circle(&admin, "Bravo", bob.id).await;
        for (circle_id, member, role) in [
            (alpha, alice.id, "admin"),
            (alpha, carol.id, "member"),
            (alpha, erin.id, "member"),
            (bravo, bob.id, "admin"),
        ] {
            sqlx::query(
                "INSERT INTO circle_members (circle_id, user_id, role) VALUES ($1, $2, $3)",
            )
            .bind(circle_id)
            .bind(member)
            .bind(role)
            .execute(&admin)
            .await
            .unwrap();
        }
        let invite_token = Token::generate();
        let alpha_invite: Uuid = sqlx::query_scalar(
            "INSERT INTO circle_invites (circle_id, token_hash, created_by, expires_at)
             VALUES ($1, $2, $3, now() + interval '7 days') RETURNING id",
        )
        .bind(alpha)
        .bind(invite_token.hash().as_slice())
        .bind(alice.id)
        .fetch_one(&admin)
        .await
        .unwrap();
        let frank_request = requester(&admin, alpha, "Frank").await;
        let gina_request = requester(&admin, alpha, "Gina").await;
        Self {
            state: state(db.api.clone()),
            db,
            alice,
            bob,
            carol,
            erin,
            alpha,
            bravo,
            alpha_invite,
            alpha_invite_token: invite_token.expose().to_owned(),
            frank_request,
            gina_request,
        }
    }

    pub fn admin(&self) -> &PgPool {
        &self.db.admin
    }
}

async fn person(admin: &PgPool, name: &str) -> Person {
    let id: Uuid =
        sqlx::query_scalar("INSERT INTO users (email, display_name) VALUES ($1, $2) RETURNING id")
            .bind(format!("{}@example.test", name.to_lowercase()))
            .bind(name)
            .fetch_one(admin)
            .await
            .unwrap();
    let (token, main) = session(admin, id, "active", "0 seconds", "0 seconds").await;
    let (_, spare_session) = session(admin, id, "active", "0 seconds", "0 seconds").await;
    Person {
        id,
        token,
        session: main,
        spare_session,
    }
}

/// Inserts a session for `user` whose creation and last use lie `age` and `idle` in the
/// past (Postgres intervals), and returns its cookie token and id. Active sessions were
/// authenticated when created; their absolute expiry is 30 days after creation.
pub async fn session(
    admin: &PgPool,
    user: Uuid,
    stage: &str,
    age: &str,
    idle: &str,
) -> (String, Uuid) {
    let token = Token::generate();
    let lifetime = if stage == "active" {
        "30 days"
    } else {
        "10 minutes"
    };
    let id: Uuid = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "INSERT INTO sessions (user_id, token_hash, stage, created_at, last_seen_at, expires_at, authenticated_at)
         VALUES ($1, $2, $3, now() - interval '{age}', now() - interval '{idle}',
                 now() - interval '{age}' + interval '{lifetime}',
                 CASE WHEN $3 = 'active' THEN now() - interval '{age}' END)
         RETURNING id"
    )))
    .bind(user)
    .bind(token.hash().as_slice())
    .bind(stage)
    .fetch_one(admin)
    .await
    .unwrap();
    (token.expose().to_owned(), id)
}

async fn circle(admin: &PgPool, name: &str, created_by: Uuid) -> Uuid {
    sqlx::query_scalar("INSERT INTO circles (name, created_by) VALUES ($1, $2) RETURNING id")
        .bind(name)
        .bind(created_by)
        .fetch_one(admin)
        .await
        .unwrap()
}

/// Someone with an account who asked to join `circle` and verified their email.
async fn requester(admin: &PgPool, circle: Uuid, name: &str) -> Uuid {
    let email = format!("{}@example.test", name.to_lowercase());
    let user: Uuid =
        sqlx::query_scalar("INSERT INTO users (email, display_name) VALUES ($1, $2) RETURNING id")
            .bind(&email)
            .bind(name)
            .fetch_one(admin)
            .await
            .unwrap();
    sqlx::query_scalar(
        "INSERT INTO join_requests (circle_id, email, display_name, locale, user_id, email_verified_at)
         VALUES ($1, $2, $3, 'fr', $4, now()) RETURNING id",
    )
    .bind(circle)
    .bind(email)
    .bind(name)
    .bind(user)
    .fetch_one(admin)
    .await
    .unwrap()
}
