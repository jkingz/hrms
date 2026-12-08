#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// M6 Payroll (#189): S16's rows for a Pay period, against Postgres.
use app::payroll::{Readiness, Row, store::readiness};
use sqlx::PgPool;

/// Acme for November 2026. Hana (HR admin); Ana is a Starter on the 10th with no bank account;
/// Ben is a Leaver on the 28th, already archived; Dan's pay changes on the 15th (and again in
/// December); Tom has no pay; Gone left in October and Next starts in December.
/// Returns (Hana's User, Dan's User).
async fn acme(pool: &PgPool) -> (String, String) {
    sqlx::raw_sql(
        "insert into company (name) values ('Acme');
         insert into employee (company_id, first_name, last_name, work_email, start_date, end_date, delete_after)
         select c.id, v.n, 'X', v.n || '@acme.test', v.s::date, v.e::date, v.d::date from company c,
           (values ('Ana', '2026-11-10', null, null), ('Ben', '2024-01-01', '2026-11-28', '2032-11-28'),
                   ('Dan', '2024-01-01', null, null), ('Gone', '2024-01-01', '2026-10-31', '2032-10-31'),
                   ('Hana', '2024-01-01', null, null), ('Next', '2026-12-01', null, null),
                   ('Tom', '2024-01-01', null, null)) v(n, s, e, d);
         insert into pay_rate (company_id, employee_id, amount, frequency, effective_date)
         select e.company_id, e.id, v.a, 'monthly', v.d::date from employee e join
           (values ('Ana', 3900, '2026-11-10'), ('Ben', 3300, '2024-01-01'),
                   ('Dan', 7000, '2024-01-01'), ('Dan', 7200, '2026-11-15'), ('Dan', 7300, '2026-12-01'),
                   ('Hana', 5000, '2024-01-01')) v(n, a, d) on v.n = e.first_name;
         insert into employee_sensitive (employee_id, company_id, bank_account_number)
         select id, company_id, '55501234' || length(first_name) from employee where first_name <> 'Ana';
         insert into app_user (company_id, employee_id, email, role)
         select company_id, id, work_email,
                case first_name when 'Hana' then 'hr_admin' else 'employee' end::user_role
         from employee where first_name in ('Hana', 'Dan')",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query_as(
        "select (select id::text from app_user where email = 'Hana@acme.test'),
                (select id::text from app_user where email = 'Dan@acme.test')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn november(pool: &PgPool, user: &str) -> Readiness {
    let mut c = pool.acquire().await.unwrap();
    readiness(&mut c, user, "2026-11").await.unwrap().unwrap()
}

fn row<'a>(r: &'a Readiness, first: &str) -> &'a Row {
    r.rows
        .iter()
        .find(|x| x.name == format!("{first} X"))
        .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_pay_period_holds_everyone_employed_in_it_with_starters_and_leavers(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    let r = november(&pool, &hana).await;
    assert_eq!(r.month, "2026-11-01");
    let names: Vec<&str> = r.rows.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Ana X", "Ben X", "Dan X", "Hana X", "Tom X"]);
    assert_eq!(row(&r, "Ana").starter.as_deref(), Some("2026-11-10"));
    assert_eq!(row(&r, "Ben").leaver.as_deref(), Some("2026-11-28"));
    let hana = row(&r, "Hana");
    assert_eq!(
        (hana.starter.as_deref(), hana.leaver.as_deref()),
        (None, None)
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn pay_and_bank_are_masked_and_pay_changes_are_the_ones_inside_the_period(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    let r = november(&pool, &hana).await;
    let dan = row(&r, "Dan");
    assert_eq!(dan.pay.as_deref(), Some("a month"));
    assert_eq!(
        dan.pay_changes,
        ["2026-11-15"],
        "not the earlier rate, nor December's"
    );
    assert!(
        row(&r, "Ana").pay_changes.is_empty(),
        "a first rate isn't a change"
    );
    assert_eq!(row(&r, "Tom").pay, None, "no pay on record");
    assert_eq!(row(&r, "Ana").bank, None, "no bank account");
    assert_eq!(dan.bank.as_deref(), Some("•••• 2343"));
    // everything the server function sends is in here
    let sent = format!("{r:?}");
    for secret in [
        "55501234", "3900.00", "7000.00", "7200.00", "7300.00", "5000.00", "3300.00",
    ] {
        assert!(!sent.contains(secret), "{secret} reaches the page");
    }
}

#[sqlx::test(migrations = "../migrations")]
async fn unpaid_days_are_this_months_approved_ones_and_pending_leave_is_listed(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    // approved over the month boundary: 1 Unpaid day in November, 2 in December
    sqlx::raw_sql(
        "insert into leave_type (company_id, name, paid) select id, 'Unpaid', false from company;
         insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days, unpaid_days, status, decision_reason)
         select e.company_id, e.id, t.id, v.s::date, v.e::date, v.d, v.d, v.st::leave_status, 'no'
         from employee e join leave_type t on t.company_id = e.company_id,
           (values ('2026-11-30', '2026-12-02', 3, 'approved'), ('2026-11-09', '2026-11-10', 2, 'pending'),
                   ('2026-11-16', '2026-11-16', 1, 'declined'), ('2026-12-07', '2026-12-07', 1, 'pending')) v(s, e, d, st)
         where e.first_name = 'Tom';
         insert into leave_request_month (company_id, request_id, month, days, unpaid_days)
         select company_id, id, m::date, d, d from leave_request,
           lateral (values (date_trunc('month', start_date), case when status = 'approved' then 1 else days end),
                           (date_trunc('month', end_date), case when status = 'approved' then 2 else 0 end)) v(m, d)
         where d > 0",
    )
    .execute(&pool)
    .await
    .unwrap();
    let pending: String = sqlx::query_scalar(
        "select id::text from leave_request where status = 'pending' and start_date = '2026-11-09'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let r = november(&pool, &hana).await;
    let tom = row(&r, "Tom");
    assert!(
        (tom.unpaid_days - 1.0).abs() < f64::EPSILON,
        "{}",
        tom.unpaid_days
    );
    assert_eq!(tom.pending_leave, [pending]);
    assert!(row(&r, "Dan").unpaid_days.abs() < f64::EPSILON);
}

#[sqlx::test(migrations = "../migrations")]
async fn only_an_hr_admin_sees_it_and_a_bad_month_means_this_one(pool: PgPool) {
    let (hana, dan) = acme(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    assert!(readiness(&mut c, &dan, "2026-11").await.unwrap().is_none());
    let now = readiness(&mut c, &hana, "next month")
        .await
        .unwrap()
        .unwrap();
    assert!(
        now.month.len() == 10 && now.month.ends_with("-01"),
        "{}",
        now.month
    );
}
