//! S16's Export (#190): the Pay period's CSV as an attachment. A plain route, so a link downloads it.

use crate::documents::signed_in;
use app::{
    db::in_company,
    payroll::{month_param, store},
};
use axum::{
    extract::Query,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use sqlx::PgPool;
use std::collections::HashMap;

/// `GET /payroll.csv?m=YYYY-MM&confirm=1`: HR admins only. With flags unresolved and no
/// `confirm`, back to S16's confirmation.
pub async fn export(
    pool: PgPool,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some((company, user)) = signed_in(&pool, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let month = q.get("m").map_or("", String::as_str);
    let confirmed = q.contains_key("confirm");
    let out = in_company(&pool, &company, async |c| {
        store::export(c, &user, month, confirmed).await
    })
    .await;
    match out {
        Ok(Some(store::Export::File(month, csv))) => (
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"payroll-{month}.csv\""),
                ),
                (header::CACHE_CONTROL, "no-store".to_owned()),
            ],
            csv,
        )
            .into_response(),
        Ok(Some(store::Export::Mapping)) => {
            Redirect::to(&format!("/payroll/columns?m={}", month_param(month))).into_response()
        }
        Ok(Some(store::Export::Confirm)) => {
            Redirect::to(&format!("/payroll?m={}&confirm=1", month_param(month))).into_response()
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "payroll export");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
