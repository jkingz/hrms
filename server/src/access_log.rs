//! S20's export (#75): the Access log as a CSV attachment. A plain route, so a link downloads it.

use crate::documents::signed_in;
use app::{db::in_company, settings};
use axum::{
    extract::Query,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use sqlx::PgPool;
use std::collections::HashMap;

/// `GET /access-log.csv?person=&viewer=`: every matching reveal, for HR admins only.
pub async fn export(
    pool: PgPool,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some((company, user)) = signed_in(&pool, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let get = |k: &str| q.get(k).map_or("", String::as_str);
    let log = in_company(&pool, &company, async |c| {
        settings::access_log(c, &user, get("person"), get("viewer"), i64::MAX).await
    })
    .await;
    match log {
        Ok(Some(log)) => (
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"access-log.csv\"",
                ),
                (header::CACHE_CONTROL, "no-store"),
            ],
            settings::access_csv(&log.rows),
        )
            .into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "access log export");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
