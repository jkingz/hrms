//! The request lifecycle (TRD §1). Server only.

use sqlx::{PgConnection, PgPool};

/// One transaction scoped to one Company. `app.company_id` is set for this transaction only,
/// so row-level security (TRD §2) limits every query in `work` to that Company. `work`
/// returning an error rolls back all its writes, so a change and its Field history rows
/// succeed or fail together. Requests get the Company from the session (`auth::in_session`);
/// scheduled jobs and sign-up pass it in.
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
