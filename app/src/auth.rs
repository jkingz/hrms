//! Passwords, sessions and sign-up (TRD §3). Server only.

use crate::db::in_company;
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use std::sync::LazyLock;

pub const COOKIE: &str = "__Host-session";
/// The NCSC's 100k most common passwords, only those of 12+ characters, lowercased.
const COMMON: &str = include_str!("common-passwords.txt");

/// The message to show when a password is refused. No composition rules (TRD §3).
pub fn password_problem(password: &str) -> Option<&'static str> {
    let n = password.chars().count();
    if n < 12 {
        return Some("Use at least 12 characters. A short phrase works well.");
    }
    if n > 256 {
        return Some("Use at most 256 characters.");
    }
    let lower = password.to_lowercase();
    if COMMON.lines().any(|l| l == lower) {
        return Some("That password is one of the most common. Try a short phrase of your own.");
    }
    None
}

/// Each hash takes 19 MiB, so a burst of sign-ins or sign-ups queues here instead of
/// running out of memory (TRD §3).
static HASHING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

/// argon2id with the crate defaults, which are OWASP's: 19 MiB, 2 passes, 1 lane.
pub async fn hash_password(password: String) -> Option<String> {
    let _turn = HASHING.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || {
        Some(
            Argon2::default()
                .hash_password(password.as_bytes())
                .ok()?
                .to_string(),
        )
    })
    .await
    .ok()?
}

pub fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// 32 random bytes as hex, for a session cookie or an invite link.
pub fn new_token() -> sqlx::Result<String> {
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|e| sqlx::Error::Protocol(format!("randomness: {e}")))?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}

/// Starts a session and returns its `Set-Cookie` value. Only the token's SHA-256 is stored.
pub async fn start_session(c: &mut PgConnection, user_id: &str) -> sqlx::Result<String> {
    let token = new_token()?;
    sqlx::query(
        "insert into session (token_hash, user_id, expires_at)
         values ($1, $2::uuid, now() + interval '8 hours')",
    )
    .bind(token_hash(&token))
    .bind(user_id)
    .execute(c)
    .await?;
    // the browser may keep it 14 days at most; the database decides when it really ends
    Ok(format!(
        "{COOKIE}={token}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=1209600"
    ))
}

/// The stored hash of the session in a `Cookie` header, to keep it when the others end.
pub(crate) fn session_hash(cookies: Option<&str>) -> Option<Vec<u8>> {
    session_token(cookies).map(token_hash)
}

fn session_token(cookies: Option<&str>) -> Option<&str> {
    cookies?
        .split(';')
        .find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

/// The Company and User ids of the session in a `Cookie` header, or None when it's missing,
/// expired or its User is disabled. Each use moves the 8-hour idle expiry, capped at 14 days.
pub async fn session(
    pool: &PgPool,
    cookies: Option<&str>,
) -> sqlx::Result<Option<(String, String)>> {
    let Some(token) = session_token(cookies) else {
        return Ok(None);
    };
    let ids: Option<(String, String)> = sqlx::query_as(
        "update session s set expires_at = least(now() + interval '8 hours', s.created_at + interval '14 days')
         from app_user u
         where s.token_hash = $1 and s.expires_at > now() and s.created_at > now() - interval '14 days'
           and u.id = s.user_id and u.disabled_at is null
         returning u.company_id::text, u.id::text",
    )
    .bind(token_hash(token))
    .fetch_optional(pool)
    .await?;
    if let Some((company, user)) = &ids {
        // the request span's ids, for the logs and the error tracker (TRD §14)
        tracing::Span::current()
            .record("company_id", company.as_str())
            .record("user_id", user.as_str());
    }
    Ok(ids)
}

/// Seconds until the session in a `Cookie` header ends, or None when it's missing or over.
/// Unlike [`session`] it doesn't move the expiry, so the page can ask without keeping itself alive.
pub async fn session_left(pool: &PgPool, cookies: Option<&str>) -> sqlx::Result<Option<i64>> {
    let Some(token) = session_token(cookies) else {
        return Ok(None);
    };
    sqlx::query_scalar(
        "select extract(epoch from s.expires_at - now())::int8
         from session s join app_user u on u.id = s.user_id
         where s.token_hash = $1 and s.expires_at > now() and s.created_at > now() - interval '14 days'
           and u.disabled_at is null",
    )
    .bind(token_hash(token))
    .fetch_optional(pool)
    .await
}

/// Checked when no User matches, so a wrong email takes as long as a wrong password.
#[expect(
    clippy::expect_used,
    reason = "hashing a constant with default parameters can't fail"
)]
static NO_USER: LazyLock<String> = LazyLock::new(|| {
    Argon2::default()
        .hash_password(b"no user has this password")
        .expect("argon2")
        .to_string()
});

pub(crate) async fn password_matches(password: String, hash: Option<String>) -> bool {
    let Ok(_turn) = HASHING.acquire().await else {
        return false;
    };
    tokio::task::spawn_blocking(move || {
        let hash = hash.unwrap_or_else(|| NO_USER.clone());
        PasswordHash::new(&hash).is_ok_and(|h| {
            Argon2::default()
                .verify_password(password.as_bytes(), &h)
                .is_ok()
        })
    })
    .await
    .unwrap_or(false)
}

/// The address a request came from: the last `X-Forwarded-For` entry, else the peer.
// shortcut: trusts the last entry, which Vercel overwrites with the client's address (no spoofing
// through it); revisit if a CDN goes in front or the origin can be reached directly.
pub fn client_ip(headers: &axum::http::HeaderMap, peer: std::net::IpAddr) -> std::net::IpAddr {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok()?.rsplit(',').next()?.trim().parse().ok())
        .unwrap_or(peer)
}

/// Login throttling (TRD §3): None while the email has 5 failures from this address, the
/// address 20, or the email 100 from anywhere, in the last 15 minutes; attempts then wait out
/// the window, even with the right password. Counting an email per address means a stranger's
/// guesses can't lock its owner out (#217); the higher cap per email still stops guessing
/// spread across addresses. Otherwise
/// records this attempt as a failure before its password is checked, so guesses sent at once
/// can't all pass the count, and returns that row's id for `release` on success.
async fn reserve(pool: &PgPool, email: &str, ip: &str) -> sqlx::Result<Option<String>> {
    let mut tx = pool.begin().await?;
    // email first, then address, in every attempt, so two attempts never wait on each other
    sqlx::query(
        "select pg_advisory_xact_lock(1, hashtext(lower($1))), pg_advisory_xact_lock(2, hashtext($2))",
    )
    .bind(email)
    .bind(ip)
    .execute(&mut *tx)
    .await?;
    let row = sqlx::query_scalar(
        "with old as (delete from sign_in_failure where at <= now() - interval '15 minutes')
         insert into sign_in_failure (email, ip)
         select $1::citext, $2::inet
         where (select count(*) from sign_in_failure
                where email = $1::citext and ip = $2::inet
                  and at > now() - interval '15 minutes') < 5
           and (select count(*) from sign_in_failure
                where email = $1::citext and at > now() - interval '15 minutes') < 100
           and (select count(*) from sign_in_failure
                where ip = $2::inet and at > now() - interval '15 minutes') < 20
         returning ctid::text",
    )
    .bind(email)
    .bind(ip)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(row)
}

/// Takes back an attempt `reserve` recorded, once its password matched.
async fn release(pool: &PgPool, row: &str) -> sqlx::Result<()> {
    // shortcut: ctid is stable here because these rows are never updated; add an id column if they are
    sqlx::query("delete from sign_in_failure where ctid = $1::tid")
        .bind(row)
        .execute(pool)
        .await
        .map(drop)
}

/// Signs in and returns a new session's `Set-Cookie` value. None for a wrong email or
/// password, a disabled User, one who hasn't set a password yet, or a throttled email or
/// address: the caller shows one message for all of them, so it never says whether the
/// email exists (TRD §3).
pub async fn sign_in(
    pool: &PgPool,
    email: &str,
    password: String,
    ip: std::net::IpAddr,
) -> sqlx::Result<Option<String>> {
    let (email, ip) = (email.trim(), ip.to_string());
    let Some(attempt) = reserve(pool, email, &ip).await? else {
        return Ok(None);
    };
    let user: Option<(String, String)> = sqlx::query_as(
        "select id::text, password_hash from app_user
         where email = $1::citext and disabled_at is null and password_hash is not null",
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;
    let hash = user.as_ref().map(|(_, h)| h.clone());
    if !password_matches(password, hash).await {
        return Ok(None);
    }
    let Some((user_id, _)) = user else {
        return Ok(None);
    };
    release(pool, &attempt).await?;
    start_session(&mut *pool.acquire().await?, &user_id)
        .await
        .map(Some)
}

/// Deletes the session in a `Cookie` header, if any, and returns the `Set-Cookie` value
/// that clears it from the browser.
pub async fn sign_out(pool: &PgPool, cookies: Option<&str>) -> sqlx::Result<String> {
    if let Some(token) = session_token(cookies) {
        sqlx::query("delete from session where token_hash = $1")
            .bind(token_hash(token))
            .execute(pool)
            .await?;
    }
    Ok(format!(
        "{COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0"
    ))
}

/// This request's `Cookie` header.
pub async fn request_cookies() -> Option<String> {
    let headers: axum::http::HeaderMap = leptos_axum::extract().await.ok()?;
    Some(
        headers
            .get(axum::http::header::COOKIE)?
            .to_str()
            .ok()?
            .to_owned(),
    )
}

/// One signed-in request's transaction, in the Company its session belongs to; `work` gets
/// the signed-in User's id. None when the request has no live session.
pub async fn in_session<T>(
    work: impl AsyncFnOnce(&mut PgConnection, String) -> sqlx::Result<T>,
) -> sqlx::Result<Option<T>> {
    let pool = leptos::prelude::expect_context::<PgPool>();
    let cookies = request_cookies().await;
    match session(&pool, cookies.as_deref()).await? {
        Some((company, user)) => in_company(&pool, &company, async |c| work(c, user).await)
            .await
            .map(Some),
        None => Ok(None),
    }
}

pub struct SignUp {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub password: String,
    pub company_name: String,
    /// The browser's IANA time zone; anything Postgres doesn't know becomes UTC
    pub time_zone: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum SignUpError {
    /// A message for the person signing up
    Invalid(&'static str),
    /// The email has an enabled User already; the reply must not say so (TRD §3)
    Taken,
    Internal,
}

/// Creates the Company, its first Employee and their HR admin User, and starts a session,
/// all in one transaction (TRD §2). Returns the session's `Set-Cookie` value.
pub async fn sign_up(pool: &PgPool, f: SignUp) -> Result<String, SignUpError> {
    let field = |s: &str| (1..=200).contains(&s.trim().chars().count());
    if !field(&f.first_name) || !field(&f.last_name) {
        return Err(SignUpError::Invalid("Enter your first and last name."));
    }
    let email = f.email.trim();
    if !valid_email(email) {
        return Err(SignUpError::Invalid(
            "Enter your work email, like name@company.com.",
        ));
    }
    if !field(&f.company_name) {
        return Err(SignUpError::Invalid("Enter your company's name."));
    }
    if let Some(problem) = password_problem(&f.password) {
        return Err(SignUpError::Invalid(problem));
    }
    let hash = hash_password(f.password)
        .await
        .ok_or(SignUpError::Internal)?;
    let company = uuid::Uuid::new_v4().to_string();
    in_company(pool, &company, async |c| {
        sqlx::query(
            "insert into company (id, name, time_zone)
             values ($1::uuid, $2, coalesce((select name from pg_timezone_names where name = $3), 'UTC'))",
        )
            .bind(&company)
            .bind(f.company_name.trim())
            .bind(&f.time_zone)
            .execute(&mut *c)
            .await?;
        let employee: String = sqlx::query_scalar(
            "insert into employee (company_id, first_name, last_name, work_email, start_date)
             values ($1::uuid, $2, $3, $4, current_date) returning id::text",
        )
        .bind(&company)
        .bind(f.first_name.trim())
        .bind(f.last_name.trim())
        .bind(email)
        .fetch_one(&mut *c)
        .await?;
        let user: String = sqlx::query_scalar(
            "insert into app_user (company_id, employee_id, email, password_hash, role)
             values ($1::uuid, $2::uuid, $3, $4, 'hr_admin') returning id::text",
        )
        .bind(&company)
        .bind(&employee)
        .bind(email)
        .bind(&hash)
        .fetch_one(&mut *c)
        .await?;
        start_session(c, &user).await
    })
    .await
    .map_err(|e| match e.as_database_error() {
        Some(d) if d.is_unique_violation() => SignUpError::Taken,
        // the message names the failure, never the submitted values
        _ => {
            tracing::error!("sign-up: {e}");
            SignUpError::Internal
        }
    })
}

/// Shaped like an address: something@domain.tld, at most 254 characters. Whether it reaches
/// anyone only an invite can tell.
pub fn valid_email(email: &str) -> bool {
    email
        .split_once('@')
        .is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && email.len() <= 254)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_is_the_last_forwarded_address_or_the_peer() {
        let peer: std::net::IpAddr = "10.0.0.9".parse().unwrap();
        let ip = |forwarded: Option<&str>| {
            let mut h = axum::http::HeaderMap::new();
            if let Some(f) = forwarded {
                h.insert("x-forwarded-for", f.parse().unwrap());
            }
            client_ip(&h, peer).to_string()
        };
        assert_eq!(ip(None), "10.0.0.9");
        // the client can write the left entries; the proxy appends the real one last
        assert_eq!(ip(Some("1.2.3.4, 203.0.113.7")), "203.0.113.7");
        assert_eq!(ip(Some("2001:db8::1")), "2001:db8::1");
        assert_eq!(ip(Some("not an address")), "10.0.0.9");
    }

    #[test]
    fn short_and_common_passwords_are_refused() {
        assert!(password_problem("eleven char").is_some());
        assert!(password_problem("harbour-lamp-41").is_none());
        // on the list, in any case
        assert!(password_problem("qwertyuiopasdfghjkl").is_some());
        assert!(password_problem("QWERTYUIOPASDFGHJKL").is_some());
        // characters, not bytes: 12 accented letters pass
        assert!(password_problem("éééééééééééé").is_none());
    }

    #[test]
    fn the_list_holds_only_passwords_long_enough_to_reach_it() {
        assert!(COMMON.lines().count() > 1000);
        assert!(
            COMMON
                .lines()
                .all(|l| l.chars().count() >= 12 && l == l.to_lowercase())
        );
    }

    #[tokio::test]
    async fn hashes_are_argon2id_with_owasp_parameters() {
        let h = hash_password("harbour-lamp-41".into()).await.unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{h}");
    }
}
