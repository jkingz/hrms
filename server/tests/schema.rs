#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// The schema self-check (check.sql) against a fresh, migrated Postgres (TRD §16).
// It raises an exception on the first failed assertion.
#[sqlx::test(migrations = "../migrations")]
async fn schema_self_check(pool: sqlx::PgPool) -> sqlx::Result<()> {
    sqlx::raw_sql(include_str!("check.sql"))
        .execute(&pool)
        .await?;
    Ok(())
}
