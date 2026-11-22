//! Database roles (TRD §2, §15): migrations run as the owner, the server as `hrms_app`.

use axum::http::StatusCode;
use sqlx::{PgConnection, PgExecutor, PgPool, postgres::PgPoolOptions};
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

/// The request lifecycle (TRD §1): one transaction scoped to one Company. `app.company_id`
/// is set for this transaction only, so row-level security (TRD §2) limits every query in
/// `work` to that Company. `work` returning an error rolls back all its writes, so a change
/// and its Field history rows succeed or fail together.
// shortcut: takes the Company id from the caller; sessions (M1) will resolve it from the cookie.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "server functions (M1) are the first caller")
)]
pub async fn in_company<T, E: From<sqlx::Error>>(
    pool: &PgPool,
    company_id: &str,
    work: impl AsyncFnOnce(&mut PgConnection) -> Result<T, E>,
) -> Result<T, E> {
    let mut tx = pool.begin().await?;
    // set_config(.., true) is SET LOCAL with a bound value: it ends with the transaction
    sqlx::query("select set_config('app.company_id', $1::uuid::text, true)")
        .bind(company_id)
        .execute(&mut *tx)
        .await?;
    let out = work(&mut tx).await?;
    tx.commit().await?;
    Ok(out)
}

/// `/healthz` (TRD §14): healthy only when the database answers.
pub async fn healthz(pool: PgPool) -> (StatusCode, &'static str) {
    match sqlx::query("select 1").execute(&pool).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(e) => {
            tracing::error!("healthz: database unavailable: {e}");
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

    /// A pool that connects as `hrms_app`, so row-level security applies, with one
    /// connection so every call reuses it.
    async fn app_pool(owner: &PgPool) -> PgPool {
        PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|c, _| {
                Box::pin(async move {
                    sqlx::query("set role hrms_app")
                        .execute(c)
                        .await
                        .map(|_| ())
                })
            })
            .connect_with((*owner.connect_options()).clone())
            .await
            .unwrap()
    }

    const A: &str = "00000000-0000-0000-0000-00000000000a";
    const B: &str = "00000000-0000-0000-0000-00000000000b";

    async fn add_employee(c: &mut PgConnection, company: &str, name: &str) -> sqlx::Result<()> {
        sqlx::query("insert into employee (company_id, first_name, last_name, work_email, start_date) values ($1::uuid, $2, 'X', $2 || '@x.test', '2026-01-05')")
            .bind(company).bind(name).execute(c).await.map(|_| ())
    }

    async fn names(pool: &PgPool, company: &str) -> Vec<String> {
        in_company(pool, company, async |c| {
            sqlx::query_scalar::<_, String>("select first_name from employee order by 1")
                .fetch_all(c)
                .await
        })
        .await
        .unwrap()
    }

    /// Two Companies, each with one Employee, created through the helper.
    async fn two_companies(pool: &PgPool) {
        for (id, name) in [(A, "Ana"), (B, "Bo")] {
            in_company(pool, id, async |c| {
                sqlx::query("insert into company (id, name) values ($1::uuid, $1)")
                    .bind(id)
                    .execute(&mut *c)
                    .await?;
                add_employee(c, id, name).await
            })
            .await
            .unwrap();
        }
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn each_company_sees_only_its_own_rows(owner: PgPool) {
        let pool = app_pool(&owner).await;
        two_companies(&pool).await;
        assert_eq!(names(&pool, A).await, ["Ana"]);
        assert_eq!(names(&pool, B).await, ["Bo"]);
        // a write naming the other Company is refused by row-level security
        let err = in_company(&pool, A, async |c| add_employee(c, B, "Eve").await).await;
        assert!(err.is_err());
        assert_eq!(names(&pool, B).await, ["Bo"]);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn no_company_set_sees_nothing(owner: PgPool) {
        let pool = app_pool(&owner).await;
        two_companies(&pool).await;
        let n: i64 = sqlx::query_scalar("select count(*) from employee")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn an_error_rolls_back_every_write(owner: PgPool) {
        let pool = app_pool(&owner).await;
        two_companies(&pool).await;
        let r: Result<(), sqlx::Error> = in_company(&pool, A, async |c| {
            add_employee(&mut *c, A, "Cy").await?;
            sqlx::query("select 1/0").execute(c).await?; // fails after the first write
            Ok(())
        })
        .await;
        assert!(r.is_err());
        assert_eq!(names(&pool, A).await, ["Ana"]);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn the_company_never_leaks_to_the_next_request(owner: PgPool) {
        let pool = app_pool(&owner).await; // one connection, so the next query reuses it
        let setting = async || {
            sqlx::query_scalar::<_, Option<String>>(
                "select nullif(current_setting('app.company_id', true), '')",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        in_company(&pool, A, async |_| Ok::<_, sqlx::Error>(()))
            .await
            .unwrap();
        assert_eq!(setting().await, None);
        let _ = in_company(&pool, A, async |_| Err::<(), _>(sqlx::Error::RowNotFound)).await;
        assert_eq!(setting().await, None);
    }
}
