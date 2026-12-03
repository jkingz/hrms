//! The two routes behind the session-timeout warning (#125, design-system §13). `public/session.js`
//! polls `left` and calls `keep` when the person chooses Stay signed in.

use app::auth;
use axum::{
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use sqlx::PgPool;

fn cookies(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::COOKIE).and_then(|v| v.to_str().ok())
}

/// `POST /api/session/left`: `{"seconds": n}`, or 401 once the session is over. Doesn't extend it.
pub async fn left(pool: PgPool, headers: HeaderMap) -> Response {
    match auth::session_left(&pool, cookies(&headers)).await {
        Ok(Some(seconds)) => (
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::CONTENT_TYPE, "application/json"),
            ],
            format!("{{\"seconds\":{seconds}}}"),
        )
            .into_response(),
        Ok(None) => StatusCode::UNAUTHORIZED.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// `POST /api/session/keep`: moves the idle expiry, as any page use does.
pub async fn keep(pool: PgPool, headers: HeaderMap) -> StatusCode {
    match auth::session(&pool, cookies(&headers)).await {
        Ok(Some(_)) => StatusCode::NO_CONTENT,
        Ok(None) => StatusCode::UNAUTHORIZED,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}
