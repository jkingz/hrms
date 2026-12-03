//! S5 CSV import's routes (#95, TRD §8): the upload, the column choices and the Import press,
//! all plain form posts that redirect back to the page. Who may do what, and every rule, is
//! decided in `app::import`.

use crate::documents::signed_in;
use app::{db::in_company, documents::display_name, import};
use axum::{
    Form,
    extract::{Multipart, Path},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use sqlx::PgPool;

fn to(q: &str) -> Response {
    Redirect::to(&format!("/people/import{q}")).into_response()
}

fn failed(what: &str, e: sqlx::Error) -> Response {
    tracing::error!(error = %e, "{what}");
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

/// `POST /api/import`, a multipart form with the `file`. On to its column match, or back with `?problem=`.
pub async fn upload(pool: PgPool, headers: HeaderMap, mut form: Multipart) -> Response {
    let Some((company, user)) = signed_in(&pool, &headers).await else {
        return StatusCode::FORBIDDEN.into_response();
    };
    // refuse before reading a byte, as the document upload does
    match in_company(&pool, &company, async |c| {
        import::may_import(c, &user).await
    })
    .await
    {
        Ok(true) => {}
        Ok(false) => return StatusCode::FORBIDDEN.into_response(),
        Err(e) => return failed("import permission", e),
    }
    let (mut name, mut bytes) = (String::new(), Vec::new());
    loop {
        let mut field = match form.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => return to("?problem=size"),
            Err(_) => return to("?problem=file"),
        };
        if field.name() != Some("file") {
            continue;
        }
        name = display_name(field.file_name().unwrap_or_default());
        bytes = Vec::new();
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) if bytes.len() + chunk.len() > import::MAX_BYTES => {
                    return to("?problem=size");
                }
                Ok(Some(chunk)) => bytes.extend_from_slice(&chunk),
                Ok(None) => break,
                Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                    return to("?problem=size");
                }
                Err(_) => return to("?problem=file"),
            }
        }
    }
    if bytes.is_empty() {
        return to("?problem=file");
    }
    match in_company(&pool, &company, async |c| {
        import::create(c, &user, &name, &bytes).await
    })
    .await
    {
        Ok(Ok(job)) => to(&format!("?job={job}")),
        Ok(Err("denied")) => StatusCode::FORBIDDEN.into_response(),
        Ok(Err(p)) => to(&format!("?problem={p}")),
        Err(e) => failed("create import", e),
    }
}

/// `POST /api/import/{job}`, the column choices as `c0`, `c1`… (a field key, or empty to skip).
pub async fn matching(
    pool: PgPool,
    job: String,
    headers: HeaderMap,
    Form(form): Form<Vec<(String, String)>>,
) -> Response {
    let Some((company, user)) = signed_in(&pool, &headers).await else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let mut choices = Vec::new();
    for (k, v) in form {
        if let Some(i) = k
            .strip_prefix('c')
            .and_then(|i| i.parse::<usize>().ok())
            .filter(|i| *i < 1000)
        {
            choices.resize(choices.len().max(i + 1), String::new());
            choices[i] = v;
        }
    }
    match in_company(&pool, &company, async |c| {
        import::save_matching(c, &user, &job, &choices).await
    })
    .await
    {
        Ok(Ok(())) => to(&format!("?job={job}&tab=review")),
        Ok(Err("denied")) => StatusCode::FORBIDDEN.into_response(),
        Ok(Err(p)) => to(&format!("?job={job}&problem={p}")),
        Err(e) => failed("save matching", e),
    }
}

/// `POST /api/import/{job}/run`: Import. One transaction, so all of it or none.
pub async fn run(pool: PgPool, Path(job): Path<String>, headers: HeaderMap) -> Response {
    let Some((company, user)) = signed_in(&pool, &headers).await else {
        return StatusCode::FORBIDDEN.into_response();
    };
    match in_company(&pool, &company, async |c| import::run(c, &user, &job).await).await {
        // a second press of Import shows the result of the first
        Ok(Ok(_)) | Ok(Err("done")) => to(&format!("?job={job}")),
        Ok(Err("denied")) => StatusCode::FORBIDDEN.into_response(),
        Ok(Err(p)) => to(&format!("?problem={p}")),
        Err(e) => failed("run import", e),
    }
}

/// `GET /import-template.csv`: every field as a column, with an example row.
pub async fn template(pool: PgPool, headers: HeaderMap) -> Response {
    let Some((company, user)) = signed_in(&pool, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match in_company(&pool, &company, async |c| {
        import::may_import(c, &user).await
    })
    .await
    {
        Ok(true) => (
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"people-template.csv\"",
                ),
                (header::CACHE_CONTROL, "no-store"),
            ],
            import::template(),
        )
            .into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => failed("import template", e),
    }
}
