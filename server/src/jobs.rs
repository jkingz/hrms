//! Scheduled jobs (TRD §10): hourly, one runner at a time, each job once per Company.
//! Jobs must be safe to repeat: a round can be cut short and run again.

use sqlx::{PgConnection, PgPool};
use std::{future::Future, pin::Pin, time::Duration};

pub type JobFn =
    for<'c> fn(&'c mut PgConnection) -> Pin<Box<dyn Future<Output = sqlx::Result<()>> + Send + 'c>>;

pub(crate) const JOBS: &[(&str, JobFn)] = &[
    ("last-day", LAST_DAY),
    ("purge", PURGE),
    ("clean-up", CLEAN_UP),
    ("carry-over", CARRY_OVER),
];

/// Last day (#205, TRD §9): archives whoever's last day is over.
const LAST_DAY: JobFn = |c| Box::pin(app::offboard::store::archive(c));

/// Purge (#206, TRD §9): deletes whoever's Purge date has come, and Exports past retention.
const PURGE: JobFn = |c| Box::pin(app::offboard::store::purge(c));

/// Carry-over (#158, TRD §6): last Leave year's unused days into this one, in the Company's
/// time zone. Every round, not only on 1 January, so a missed day or a late change to last
/// year is still carried; it writes only what changed.
const CARRY_OVER: JobFn = |c| {
    Box::pin(async move {
        let year: i32 = sqlx::query_scalar(
            "select extract(year from now() at time zone time_zone)::int from company
             where id = current_setting('app.company_id')::uuid",
        )
        .fetch_one(&mut *c)
        .await?;
        app::leave::store::carry_over(c, year.into()).await
    })
};

/// Clean-up (TRD §10): deletes this Company's expired sessions, and its imports left unfinished
/// for 30 days (their rows go with them). Repeating it finds nothing new.
// shortcut: expired invites join this once that table is used (M4).
const CLEAN_UP: JobFn = |c| {
    Box::pin(async move {
        sqlx::query(
            "delete from session s using app_user u
             where u.id = s.user_id and s.expires_at <= now()
               and u.company_id = current_setting('app.company_id')::uuid",
        )
        .execute(&mut *c)
        .await?;
        sqlx::query(
            "delete from import_job where status <> 'imported' and created_at < now() - interval '30 days'
               and company_id = current_setting('app.company_id')::uuid",
        )
        .execute(c)
        .await
        .map(|_| ())
    })
};

/// Any fixed key works; every runner must use the same one.
const LOCK_KEY: i64 = 0x6872_6d73_6a6f_6273; // "hrmsjobs"

/// Runs a round now, then every hour, until `stop` changes; a round under way finishes first,
/// so the returned task ends once it's safe to exit.
pub fn spawn(
    pool: PgPool,
    files: crate::files::Files,
    mut stop: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut every_hour = tokio::time::interval(Duration::from_secs(3600));
        every_hour.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = every_hour.tick() => {}
                _ = stop.changed() => return,
            }
            if let Err(e) = run_round(&pool, JOBS).await {
                tracing::error!("scheduled jobs: {e}");
            }
            if let Err(e) = crate::documents::delete_closed(&pool, &files).await {
                tracing::error!("delete closed companies: {e}");
            }
            // bytes no Document points at, left by a crash mid-upload
            if let Err(e) = crate::documents::sweep(&pool, &files).await {
                tracing::error!("sweep stored files: {e}");
            }
        }
    })
}

/// Runs every job for every Company. Returns false when another runner holds the lock,
/// in which case this round is skipped.
pub async fn run_round(pool: &PgPool, jobs: &[(&str, JobFn)]) -> sqlx::Result<bool> {
    // a transaction-level lock: released when `lock` ends, even if this round fails midway
    let mut lock = pool.begin().await?;
    let got: bool = sqlx::query_scalar("select pg_try_advisory_xact_lock($1)")
        .bind(LOCK_KEY)
        .fetch_one(&mut *lock)
        .await?;
    if !got {
        return Ok(false);
    }
    let companies: Vec<String> = sqlx::query_scalar("select id::text from company_ids() id")
        .fetch_all(&mut *lock)
        .await?;
    for company_id in &companies {
        for (name, job) in jobs {
            // each job gets its own transaction, so one failure undoes only its own writes
            if let Err(e) = app::db::in_company(pool, company_id, async |c| job(c).await).await {
                tracing::error!(job = name, company_id, "scheduled job failed: {e}");
            }
        }
    }
    lock.commit().await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::tests::app_pool, http::test_logs};

    const A: &str = "00000000-0000-0000-0000-00000000000a";
    const B: &str = "00000000-0000-0000-0000-00000000000b";

    /// Company A has one Employee, B has two. The owner role skips RLS, so seeding is direct.
    async fn seed(owner: &PgPool) {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "insert into company (id, name) values ('{A}', 'A'), ('{B}', 'B');
             insert into employee (company_id, first_name, last_name, work_email, start_date) values
                ('{A}', 'Ana', 'X', 'ana@x.test', '2026-01-05'),
                ('{B}', 'Bo', 'X', 'bo@x.test', '2026-01-05'),
                ('{B}', 'Bea', 'X', 'bea@x.test', '2026-01-05')"
        )))
        .execute(owner)
        .await
        .unwrap();
    }

    /// Writes how many Employees it can see, under the Company it runs for. Repeatable.
    const RECORD: JobFn = |c| {
        Box::pin(async move {
            sqlx::query(
                "insert into department (company_id, name)
                 select current_setting('app.company_id')::uuid, 'saw ' || count(*) from employee
                 on conflict do nothing",
            )
            .execute(c)
            .await
            .map(|_| ())
        })
    };
    /// Fails for a Company with exactly one Employee (A).
    const FAIL_FOR_A: JobFn = |c| {
        Box::pin(async move {
            sqlx::query("select 1 / (count(*) - 1) from employee")
                .execute(c)
                .await
                .map(|_| ())
        })
    };
    const SLOW: JobFn = |c| {
        Box::pin(async move {
            sqlx::query("select pg_sleep(0.2)")
                .execute(c)
                .await
                .map(|_| ())
        })
    };

    async fn departments(owner: &PgPool) -> Vec<(String, String)> {
        sqlx::query_as("select company_id::text, name from department order by 1, 2")
            .fetch_all(owner)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn each_job_runs_once_per_company_and_sees_only_its_rows(owner: PgPool) {
        seed(&owner).await;
        let pool = app_pool(&owner, 3).await;
        let expected = [(A.into(), "saw 1".into()), (B.into(), "saw 2".into())];

        assert!(run_round(&pool, &[("record", RECORD)]).await.unwrap());
        assert_eq!(departments(&owner).await, expected);
        // a second round changes nothing
        assert!(run_round(&pool, &[("record", RECORD)]).await.unwrap());
        assert_eq!(departments(&owner).await, expected);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn a_failing_job_is_logged_and_the_rest_still_run(owner: PgPool) {
        seed(&owner).await;
        let pool = app_pool(&owner, 3).await;
        let (logs, _guard) = test_logs::capture();

        let jobs = [("fail_for_a", FAIL_FOR_A), ("record", RECORD)];
        assert!(run_round(&pool, &jobs).await.unwrap());
        assert_eq!(departments(&owner).await.len(), 2);

        let errors: Vec<_> = logs
            .text()
            .lines()
            .filter(|l| l.contains("ERROR"))
            .map(str::to_owned)
            .collect();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(
            errors[0].contains("fail_for_a") && errors[0].contains(A),
            "{errors:?}"
        );
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn only_one_of_two_runners_runs_the_round(owner: PgPool) {
        seed(&owner).await;
        let pool = app_pool(&owner, 4).await;
        let jobs = [("slow", SLOW)];
        let (first, second) = tokio::join!(run_round(&pool, &jobs), run_round(&pool, &jobs));
        let mut ran = [first.unwrap(), second.unwrap()];
        ran.sort();
        assert_eq!(ran, [false, true]);
        // the lock ends with the round, so the next round runs
        assert!(run_round(&pool, &jobs).await.unwrap());
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn clean_up_deletes_only_expired_sessions_and_can_repeat(owner: PgPool) {
        seed(&owner).await;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "insert into app_user (id, company_id, email) values
                ('00000000-0000-0000-0000-0000000000a1', '{A}', 'ana@x.test'),
                ('00000000-0000-0000-0000-0000000000b1', '{B}', 'bo@x.test');
             insert into session (token_hash, user_id, expires_at) values
                ('\\x01', '00000000-0000-0000-0000-0000000000a1', now() - interval '1 minute'),
                ('\\x02', '00000000-0000-0000-0000-0000000000a1', now() + interval '1 hour'),
                ('\\x03', '00000000-0000-0000-0000-0000000000b1', now() - interval '1 day')"
        )))
        .execute(&owner)
        .await
        .unwrap();
        let pool = app_pool(&owner, 3).await;
        let left = async || -> Vec<Vec<u8>> {
            sqlx::query_scalar("select token_hash from session")
                .fetch_all(&owner)
                .await
                .unwrap()
        };
        for _ in 0..2 {
            assert!(run_round(&pool, JOBS).await.unwrap());
            assert_eq!(left().await, [vec![2u8]]);
        }
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn carry_over_runs_for_each_companys_leave_year_and_can_repeat(owner: PgPool) {
        seed(&owner).await;
        // Kiritimati is UTC+14, so its Leave year can turn before UTC's
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "update company set time_zone = 'Pacific/Kiritimati' where id = '{A}';
             update employee set start_date = '2024-01-08';
             insert into leave_type (company_id, name, yearly_allowance, carry_over)
             values ('{A}', 'Annual', 20, true), ('{B}', 'Annual', 25, false)"
        )))
        .execute(&owner)
        .await
        .unwrap();
        let pool = app_pool(&owner, 3).await;
        let carried = async || -> Vec<(String, String, i32, String)> {
            sqlx::query_as(
                "select a.company_id::text, trim_scale(a.carried_over)::text,
                        (select count(*)::int from field_change f where f.field like 'carried_over%'),
                        a.year::text = extract(year from now() at time zone c.time_zone)::text
                 from leave_allowance a join company c on c.id = a.company_id",
            )
            .fetch_all(&owner)
            .await
            .unwrap()
            .into_iter()
            .map(|(co, n, rows, this): (String, String, i32, bool)| (co, n, rows, this.to_string()))
            .collect()
        };
        for _ in 0..2 {
            assert!(run_round(&pool, JOBS).await.unwrap());
            // A's one Employee carries last year's 20 into its current Leave year; B's type doesn't carry
            assert_eq!(
                carried().await,
                [(A.to_owned(), "20".to_owned(), 1, "true".to_owned())]
            );
        }
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn clean_up_deletes_imports_left_unfinished_for_30_days(owner: PgPool) {
        seed(&owner).await;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "insert into import_job (company_id, filename, status, created_at) values
                ('{A}', 'old draft', 'previewed', now() - interval '31 days'),
                ('{B}', 'old draft', 'mapping', now() - interval '31 days'),
                ('{A}', 'new draft', 'mapping', now() - interval '29 days'),
                ('{A}', 'old import', 'imported', now() - interval '31 days')"
        )))
        .execute(&owner)
        .await
        .unwrap();
        let pool = app_pool(&owner, 3).await;
        assert!(run_round(&pool, JOBS).await.unwrap());
        let left: Vec<String> = sqlx::query_scalar("select filename from import_job order by 1")
            .fetch_all(&owner)
            .await
            .unwrap();
        assert_eq!(left, ["new draft", "old import"]);
    }

    /// One row per Employee: name, Purge date, version, login disabled, sessions left, Field history.
    async fn archive_state(owner: &PgPool) -> Vec<String> {
        sqlx::query_scalar(
            "select concat_ws('|', e.first_name, coalesce((e.delete_after - e.end_date > 0)::text, '-'), e.version,
                    u.disabled_at is not null, (select count(*) from session s where s.user_id = u.id),
                    (select string_agg(f.field || ' ' || f.source, ',' order by f.field) from field_change f where f.employee_id = e.id))
             from employee e join app_user u on u.employee_id = e.id order by e.first_name",
        )
        .fetch_all(owner)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn the_last_day_job_archives_once_the_day_is_over_in_the_companys_time_zone(
        owner: PgPool,
    ) {
        seed(&owner).await;
        // Kiritimati is 25 hours ahead of Pago Pago: the day that is still on in B is over in A.
        // Ana and Bo share it as their last day; Bea's passed a month ago, as after a missed run
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "update company set time_zone = 'Pacific/Kiritimati', retention_months = 12 where id = '{A}';
             update company set time_zone = 'Pacific/Pago_Pago', retention_months = 24 where id = '{B}';
             update employee set start_date = '2020-01-06', offboard_reason = 'Retired',
                    end_date = (now() at time zone 'Pacific/Pago_Pago')::date - case first_name when 'Bea' then 30 else 0 end;
             insert into app_user (company_id, employee_id, email) select company_id, id, work_email from employee;
             insert into session (token_hash, user_id, expires_at)
                select sha256(id::text::bytea), id, now() + interval '1 hour' from app_user"
        )))
        .execute(&owner)
        .await
        .unwrap();
        let pool = app_pool(&owner, 3).await;
        let archived = "delete_after system,disabled_at system";
        for _ in 0..2 {
            assert!(run_round(&pool, JOBS).await.unwrap());
            assert_eq!(
                archive_state(&owner).await,
                [
                    format!("Ana|true|2|t|0|{archived}"),
                    format!("Bea|true|2|t|0|{archived}"),
                    "Bo|-|1|f|1".to_owned(),
                ]
            );
        }
        let dates: Vec<(String, bool)> = sqlx::query_as(
            "select e.first_name, e.delete_after = (e.end_date + make_interval(months => c.retention_months))::date
                    and f.new_value = e.delete_after::text
             from employee e join company c on c.id = e.company_id
             join field_change f on f.employee_id = e.id and f.field = 'delete_after' order by 1",
        )
        .fetch_all(&owner)
        .await
        .unwrap();
        assert_eq!(dates, [("Ana".to_owned(), true), ("Bea".to_owned(), true)]);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn nobody_is_purged_before_the_date_in_their_companys_time_zone(owner: PgPool) {
        seed(&owner).await;
        // tomorrow in Pago Pago has already come in Kiritimati, 25 hours ahead. Ana and Bo share it
        // as their Purge date; Bea still works there
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "update company set time_zone = 'Pacific/Kiritimati' where id = '{A}';
             update company set time_zone = 'Pacific/Pago_Pago' where id = '{B}';
             update employee set start_date = '2019-01-07', end_date = '2020-01-31',
                    delete_after = (now() at time zone 'Pacific/Pago_Pago')::date + 1 where first_name <> 'Bea'"
        )))
        .execute(&owner)
        .await
        .unwrap();
        let pool = app_pool(&owner, 3).await;
        let left = async || -> Vec<String> {
            sqlx::query_scalar("select first_name from employee order by 1")
                .fetch_all(&owner)
                .await
                .unwrap()
        };
        for _ in 0..2 {
            assert!(run_round(&pool, JOBS).await.unwrap());
            assert_eq!(left().await, ["Bea", "Bo"]);
        }
        // a day missed is caught up
        sqlx::query("update employee set delete_after = delete_after - 3 where first_name = 'Bo'")
            .execute(&owner)
            .await
            .unwrap();
        assert!(run_round(&pool, JOBS).await.unwrap());
        assert_eq!(left().await, ["Bea"]);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn exports_are_deleted_once_older_than_their_companys_retention_period(owner: PgPool) {
        seed(&owner).await;
        // A keeps 12 months and B 36; each has an Export from 13 months ago and one from 11.
        // With no Retention period at all, this and last month's Exports still stay
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "update company set retention_months = case id when '{A}' then 12 else 36 end;
             insert into company (id, name, retention_months) values ('00000000-0000-0000-0000-00000000000c', 'C', 0);
             insert into payroll_export (company_id, period_start, period_end, exported_at, columns, rows)
             select c.id, m, m + interval '1 month - 1 day', now() - make_interval(months => n, mins => 1), '[]', '[]'
             from company c, unnest(array[0, 1, 2, 11, 13]) n,
                  lateral (select (date_trunc('month', now()) - make_interval(months => n))::date as m) p
             where (n > 2) = (c.name <> 'C')"
        )))
        .execute(&owner)
        .await
        .unwrap();
        let pool = app_pool(&owner, 3).await;
        for _ in 0..2 {
            assert!(run_round(&pool, JOBS).await.unwrap());
            let left: Vec<String> = sqlx::query_scalar(
                "select c.name || ' ' || string_agg((extract(year from a) * 12 + extract(month from a))::int::text, ',' order by a)
                 from company c join payroll_export x on x.company_id = c.id,
                      lateral age(date_trunc('month', now()), x.period_start::timestamptz) a
                 group by c.name order by 1",
            )
            .fetch_all(&owner)
            .await
            .unwrap();
            assert_eq!(left, ["A 11", "B 11,13", "C 0,1"]);
        }
    }
}
