#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// M7 Offboard (#203): S13's plan and confirm, against Postgres.
use app::employees::history_of;
use app::leave::store::{Refusal, request};
use app::offboard::store::{cancel, leavers, offboard, view};
use sqlx::PgPool;
use std::collections::BTreeMap;

/// Acme with Annual leave (20 a year). Hana (HR admin) and Lina (a login, Hana's report); Omar and
/// Ben report to Lina. Lina has approved Annual leave from 10 to 11, pending from 20 to 21, and
/// approved from 30 to 31 days from today.
async fn acme(pool: &PgPool) {
    sqlx::raw_sql(
        "insert into company (name, retention_months, date_format) values ('Acme', 72, 'D MMM YYYY');
         insert into leave_type (company_id, name, paid, yearly_allowance) select id, 'Annual', true, 20 from company;
         insert into employee (company_id, first_name, last_name, work_email, start_date)
         select c.id, n, 'X', n || '@acme.test', '2024-01-01' from company c, unnest('{Hana,Lina,Omar,Ben}'::text[]) n;
         update employee set manager_id = (select id from employee where first_name = 'Hana') where first_name = 'Lina';
         update employee set manager_id = (select id from employee where first_name = 'Lina') where first_name in ('Omar', 'Ben');
         insert into app_user (company_id, employee_id, email, role)
         select company_id, id, work_email, case first_name when 'Hana' then 'hr_admin' else 'employee' end::user_role
         from employee where first_name in ('Hana', 'Lina');
         insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days, status)
         select e.company_id, e.id, t.id, current_date + n, current_date + n + 1, 2, s::leave_status
         from employee e, leave_type t, (values (10, 'approved'), (20, 'pending'), (30, 'approved')) v(n, s)
         where e.first_name = 'Lina';
         insert into leave_request_month (company_id, request_id, month, days)
         select company_id, id, date_trunc('month', start_date)::date, 2 from leave_request",
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn one(pool: &PgPool, sql: &'static str) -> String {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

async fn employee(pool: &PgPool, first: &str) -> String {
    sqlx::query_scalar("select id::text from employee where first_name = $1")
        .bind(first)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn user(pool: &PgPool, first: &str) -> String {
    sqlx::query_scalar("select id::text from app_user where email = $1 || '@acme.test'")
        .bind(first)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// ISO, n days from today.
async fn day(pool: &PgPool, n: i32) -> String {
    sqlx::query_scalar("select ((now() at time zone time_zone)::date + $1)::text from company")
        .bind(n)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Confirms S13 as `by`, the way a request does: one transaction, rolled back on an error.
async fn confirm(
    pool: &PgPool,
    by: &str,
    who: &str,
    last: &str,
    managers: &[(&str, &str)],
) -> Result<(), String> {
    let mut tx = pool.begin().await.unwrap();
    let mut to = BTreeMap::new();
    for (report, manager) in managers {
        let m = match *manager {
            "none" => "none".to_owned(),
            m => employee(pool, m).await,
        };
        to.insert(employee(pool, report).await, m);
    }
    let (u, e) = (user(pool, by).await, employee(pool, who).await);
    let r = offboard(&mut tx, &u, &e, last, "Resigned", " Moving away ", &to)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    r
}

const MOVED: [(&str, &str); 2] = [("Omar", "Hana"), ("Ben", "none")];

#[sqlx::test(migrations = "../migrations")]
async fn offboarding_sets_the_end_date_moves_reports_and_cancels_only_later_leave(pool: PgPool) {
    acme(&pool).await;
    let last = day(&pool, 15).await;
    let (hana, lina) = (user(&pool, "Hana").await, employee(&pool, "Lina").await);

    // S13 says it first, and changes nothing
    let mut c = pool.acquire().await.unwrap();
    let typed = app::format::date(&last, "D MMM YYYY");
    let o = view(&mut c, &hana, &lina, &typed).await.unwrap().unwrap();
    let plan = o.plan.unwrap();
    assert_eq!(plan.iso, last);
    assert_eq!(plan.cancelled.len(), 2, "{:?}", plan.cancelled);
    assert!(plan.across.is_empty());
    assert_eq!(plan.reports.len(), 2);
    assert_eq!(plan.kept, "6 years");
    assert_eq!(
        one(&pool, "select count(*)::text from field_change").await,
        "0"
    );

    confirm(&pool, "Hana", "Lina", &last, &MOVED).await.unwrap();
    assert_eq!(
        one(
            &pool,
            "select end_date || '|' || offboard_reason from employee where first_name = 'Lina'"
        )
        .await,
        format!("{last}|Resigned: Moving away")
    );
    assert_eq!(
        one(
            &pool,
            "select string_agg(status::text, ',' order by start_date) from leave_request"
        )
        .await,
        "approved,withdrawn,cancelled"
    );
    assert_eq!(
        one(&pool, "select string_agg(e.first_name || '>' || coalesce(m.first_name, '-'), ',' order by e.first_name)
                    from employee e left join employee m on m.id = e.manager_id where e.first_name in ('Ben', 'Omar')").await,
        "Ben>-,Omar>Hana"
    );
    assert_eq!(
        one(&pool, "select string_agg(field, ',' order by field) from field_change where changed_by_name = 'Hana X'").await,
        "end_date,manager_id,manager_id,offboard_reason,status,status"
    );
    // confirmed twice changes nothing more
    let again = confirm(&pool, "Hana", "Lina", &day(&pool, 16).await, &MOVED).await;
    assert!(again.unwrap_err().contains("leaving already"));

    // HR's home lists the last day; her manager doesn't see why she left
    let l = leavers(&mut c, &hana).await.unwrap().unwrap();
    assert_eq!(l, [(lina.clone(), "Lina X".to_owned(), typed)]);
    let lina_user = user(&pool, "Lina").await;
    assert_eq!(leavers(&mut c, &lina_user).await.unwrap(), None);
    for (hr, seen) in [(true, true), (false, false)] {
        let h = history_of(&mut c, &lina, false, false, hr).await.unwrap();
        assert_eq!(h.events.iter().any(|e| e.field == "offboard reason"), seen);
        assert!(h.events.iter().any(|e| e.field == "end date"));
    }

    // and no leave can be asked for past the last day
    let kind = one(&pool, "select id::text from leave_type").await;
    let (from, to) = (day(&pool, 14).await, day(&pool, 18).await);
    let r = request(&mut c, &lina_user, &kind, &from, &to, "", false)
        .await
        .unwrap();
    assert_eq!(r.unwrap_err(), Refusal::AfterLastDay(last));
}

#[sqlx::test(migrations = "../migrations")]
async fn the_balance_counts_leave_after_the_last_day_as_returned(pool: PgPool) {
    acme(&pool).await;
    // all three requests in one Leave year, whatever today is; first out of each other's way, since
    // the no-overlap rule is checked row by row
    sqlx::raw_sql(
        "update leave_request set start_date = start_date + 1000, end_date = end_date + 1000;
         update leave_request set start_date = make_date(extract(year from current_date)::int + 1, 1, 1) + (start_date - 1000 - current_date),
                                  end_date = make_date(extract(year from current_date)::int + 1, 1, 1) + (end_date - 1000 - current_date);
         update leave_request_month m set month = date_trunc('month', r.start_date)::date from leave_request r where r.id = m.request_id",
    )
    .execute(&pool)
    .await
    .unwrap();
    let typed = one(&pool, "select to_char(make_date(extract(year from current_date)::int + 1, 1, 16), 'FMDD Mon YYYY')").await;
    let mut c = pool.acquire().await.unwrap();
    let o = view(
        &mut c,
        &user(&pool, "Hana").await,
        &employee(&pool, "Lina").await,
        &typed,
    )
    .await
    .unwrap()
    .unwrap();
    // 20 less the 2 taken before; the 2 after come back
    assert_eq!(o.plan.unwrap().left, ["18 of 20 Annual days"]);
}

#[sqlx::test(migrations = "../migrations")]
async fn refused_with_unassigned_reports_leave_across_the_day_or_a_bad_day(pool: PgPool) {
    acme(&pool).await;
    let last = day(&pool, 15).await;
    for (managers, missing) in [
        (&[][..], "Ben X, Omar X"),
        (&[("Omar", "Hana")][..], "Ben X"),
        // not to the leaver, nor to themselves
        (&[("Omar", "Lina"), ("Ben", "Ben")][..], "Ben X, Omar X"),
    ] {
        let e = confirm(&pool, "Hana", "Lina", &last, managers)
            .await
            .unwrap_err();
        assert!(e.contains(&format!("manager for {missing} before")), "{e}");
    }
    let across = confirm(&pool, "Hana", "Lina", &day(&pool, 10).await, &MOVED).await;
    assert!(across.unwrap_err().contains("across the last day"));
    for bad in [day(&pool, -1).await, "soon".to_owned()] {
        let e = confirm(&pool, "Hana", "Lina", &bad, &MOVED)
            .await
            .unwrap_err();
        assert_eq!(e, "Choose today or a later day");
    }
    let by_lina = confirm(&pool, "Lina", "Omar", &last, &[]).await;
    assert!(by_lina.unwrap_err().contains("Only HR admins"));
    assert_eq!(
        one(
            &pool,
            "select count(*)::text from employee where end_date is not null"
        )
        .await,
        "0"
    );
    assert_eq!(
        one(&pool, "select count(*)::text from field_change").await,
        "0"
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn the_last_hr_admin_stays_and_one_who_is_leaving_does_not_count(pool: PgPool) {
    acme(&pool).await;
    let last = day(&pool, 15).await;
    let to_omar = [("Lina", "Omar")];
    let sole = confirm(&pool, "Hana", "Hana", &last, &to_omar).await;
    assert!(sole.unwrap_err().contains("only HR admin"));

    // Lina becomes HR too; once she is leaving, Hana is the last again
    sqlx::raw_sql("update app_user set role = 'hr_admin' where email = 'Lina@acme.test'")
        .execute(&pool)
        .await
        .unwrap();
    confirm(&pool, "Hana", "Lina", &last, &MOVED).await.unwrap();
    let sole = confirm(
        &pool,
        "Hana",
        "Hana",
        &last,
        &[("Lina", "Omar"), ("Omar", "none")],
    )
    .await;
    assert!(sole.unwrap_err().contains("only HR admin"));
}

/// Cancels the offboarding as `by`, the way a request does.
async fn call_it_off(pool: &PgPool, by: &str, who: &str) -> Result<(), String> {
    let (u, e) = (user(pool, by).await, employee(pool, who).await);
    let mut tx = pool.begin().await.unwrap();
    let r = cancel(&mut tx, &u, &e).await.unwrap();
    tx.commit().await.unwrap();
    r
}

#[sqlx::test(migrations = "../migrations")]
async fn cancelling_clears_the_end_date_and_reason_and_restores_nothing_else(pool: PgPool) {
    acme(&pool).await;
    let last = day(&pool, 15).await;
    let early = call_it_off(&pool, "Hana", "Lina").await;
    assert!(early.unwrap_err().contains("aren't leaving"));
    confirm(&pool, "Hana", "Lina", &last, &MOVED).await.unwrap();

    let by_lina = call_it_off(&pool, "Lina", "Lina").await;
    assert!(by_lina.unwrap_err().contains("Only HR admins"));
    let before = one(&pool, "select count(*)::text from field_change").await;
    call_it_off(&pool, "Hana", "Lina").await.unwrap();

    assert_eq!(
        one(&pool, "select count(*)::text from employee where end_date is not null or offboard_reason is not null").await,
        "0"
    );
    // both old values stay in Field history, under who cancelled
    assert_eq!(
        one(&pool, "select string_agg(field || '=' || old_value, ',' order by field) from field_change
                    where new_value is null and field in ('end_date', 'offboard_reason') and changed_by_name = 'Hana X'").await,
        format!("end_date={last},offboard_reason=Resigned: Moving away")
    );
    // the leave and the reports stay as the offboarding left them
    assert_eq!(
        one(
            &pool,
            "select string_agg(status::text, ',' order by start_date) from leave_request"
        )
        .await,
        "approved,withdrawn,cancelled"
    );
    assert_eq!(
        one(&pool, "select count(*)::text from employee m join employee e on e.manager_id = m.id where m.first_name = 'Lina'").await,
        "0"
    );
    // a second click writes nothing more: the two rows above are all there is
    let again = call_it_off(&pool, "Hana", "Lina").await;
    assert!(again.unwrap_err().contains("aren't leaving"));
    let after = one(&pool, "select count(*)::text from field_change").await;
    assert_eq!(
        after.parse::<i64>().unwrap() - before.parse::<i64>().unwrap(),
        2
    );
    // employed again, so they can be offboarded again
    confirm(&pool, "Hana", "Lina", &last, &[]).await.unwrap();
}

#[sqlx::test(migrations = "../migrations")]
async fn cancelling_works_on_the_last_day_and_is_refused_after_it(pool: PgPool) {
    acme(&pool).await;
    let (hana, lina) = (user(&pool, "Hana").await, employee(&pool, "Lina").await);
    let mut c = pool.acquire().await.unwrap();
    for (n, open) in [(-1, false), (0, true)] {
        sqlx::query("update employee set end_date = $1::date, offboard_reason = 'Retired' where first_name = 'Lina'")
            .bind(day(&pool, n).await)
            .execute(&pool)
            .await
            .unwrap();
        let o = view(&mut c, &hana, &lina, "").await.unwrap().unwrap();
        assert_eq!(o.cancellable, open);
        let r = call_it_off(&pool, "Hana", "Lina").await;
        assert_eq!(r.is_ok(), open, "{r:?}");
        let set = one(
            &pool,
            "select count(end_date)::text from employee where first_name = 'Lina'",
        )
        .await;
        assert_eq!(set, if open { "0" } else { "1" });
    }
}
