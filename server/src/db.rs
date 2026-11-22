//! Database roles (TRD §2, §15): migrations run as the owner, the server as `hrms_app`.

use axum::http::StatusCode;
use sqlx::{PgExecutor, PgPool, postgres::PgPoolOptions};
use std::time::Duration;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../migrations");

/// `server migrate`: applies pending migrations as the owner role, then exits.
pub async fn migrate(owner_url: &str) -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect(owner_url).await?;
    MIGRATOR.run(&pool).await?;
    Ok(())
}

/// Connects as the app role, refusing a role that RLS wouldn't apply to.
pub async fn connect_app(app_url: &str) -> Result<PgPool, Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new()
        // a health check must answer quickly when the database is gone
        .acquire_timeout(Duration::from_secs(3))
        .connect(app_url)
        .await?;
    if !is_restricted(&pool).await? {
        return Err("APP_DATABASE_URL must use the hrms_app role: this role owns tables or bypasses row-level security".into());
    }
    Ok(pool)
}

/// True when the connected role isn't a superuser, can't bypass RLS, and neither owns
/// a table nor belongs to a role that does.
async fn is_restricted(db: impl PgExecutor<'_>) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "select not (rolsuper or rolbypassrls)
            and not exists (select from pg_tables where schemaname = 'public'
                            and pg_has_role(current_user, tableowner, 'MEMBER'))
         from pg_roles where rolname = current_user",
    )
    .fetch_one(db)
    .await
}

/// `/healthz` (TRD §14): healthy only when the database answers.
pub async fn healthz(pool: PgPool) -> (StatusCode, &'static str) {
    match sqlx::query("select 1").execute(&pool).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(e) => {
            // shortcut: plain log line, not tracing JSON (TRD §14); switch with the logging ticket (#2).
            leptos::logging::error!("healthz: database unavailable: {e}");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test(migrations = "../migrations")]
    async fn only_the_app_role_counts_as_restricted(pool: PgPool) -> sqlx::Result<()> {
        // the test pool connects as the superuser that owns the tables
        assert!(!is_restricted(&pool).await?);

        let mut conn = pool.acquire().await?;
        sqlx::query("set role hrms_app").execute(&mut *conn).await?;
        assert!(is_restricted(&mut *conn).await?);
        Ok(())
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn healthz_follows_the_database(pool: PgPool) {
        assert_eq!(healthz(pool.clone()).await.0, StatusCode::OK);
        pool.close().await;
        assert_eq!(healthz(pool).await.0, StatusCode::SERVICE_UNAVAILABLE);
    }
}
