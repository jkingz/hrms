#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// M5 Leave (#152): Balances and submitting a leave request, against Postgres.
use app::leave::store::{Refusal, balances, record, request};
use sqlx::PgPool;

/// Acme with Annual (20 a year, carried over, overflow unpaid), Sick (Untracked), Training
/// (5 a year, overflow blocked) and Unpaid (Untracked, not paid), and MLK Day on 19 Jan 2026; Hana (HR admin) manages Ruth; Sam has no manager.
/// Returns (Ruth's User, Ruth's Employee, Sam's User, Hana's Employee).
async fn acme(pool: &PgPool) -> (String, String, String, String) {
    sqlx::query_as(
        "with c as (insert into company (name) values ('Acme') returning id),
              t as (insert into leave_type (company_id, name, paid, yearly_allowance, carry_over, overflow_as_unpaid)
                    select id, n, n <> 'Unpaid', a, n = 'Annual', n = 'Annual' from c,
                           (values ('Annual', 20::numeric), ('Sick', null), ('Training', 5), ('Unpaid', null)) v(n, a)),
              h as (insert into holiday (company_id, day, name) select id, '2026-01-19', 'MLK Day' from c),
              hana as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                       select id, 'Hana', 'Kim', 'hana@acme.test', '2024-01-01' from c returning id, company_id),
              e as (insert into employee (company_id, first_name, last_name, work_email, start_date, manager_id)
                    select company_id, n, 'X', n || '@acme.test', '2024-01-01', case when n = 'Ruth' then hana.id end
                    from hana, unnest('{Ruth,Sam}'::text[]) n returning id, company_id, first_name),
              u as (insert into app_user (company_id, employee_id, email, role)
                    select company_id, id, first_name || '@acme.test', 'employee'::user_role from e
                    union all select company_id, id, 'hana@acme.test', 'hr_admin'::user_role from hana
                    returning id, employee_id)
         select (select u.id::text from u join e on e.id = u.employee_id where first_name = 'Ruth'),
                (select id::text from e where first_name = 'Ruth'),
                (select u.id::text from u join e on e.id = u.employee_id where first_name = 'Sam'),
                (select id::text from hana)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Books leave for Employee `e` straight into the tables, one month row per request.
async fn booked(
    pool: &PgPool,
    e: &str,
    kind: &str,
    start: &str,
    end: &str,
    days: i32,
    status: &str,
) {
    sqlx::query(
        "with r as (insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days, status, decision_reason)
                    select e.company_id, e.id, t.id, $3::date, $4::date, $5, $6::leave_status, 'no'
                    from employee e join leave_type t on t.company_id = e.company_id and t.name = $2
                    where e.id = $1::uuid returning id, company_id, start_date, days)
         insert into leave_request_month (company_id, request_id, month, days)
         select company_id, id, date_trunc('month', start_date)::date, days from r",
    )
    .bind(e).bind(kind).bind(start).bind(end).bind(days).bind(status)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "../migrations")]
async fn a_balance_is_allowance_carried_over_and_adjustment_less_approved_days(pool: PgPool) {
    let (_, ruth, ..) = acme(&pool).await;
    sqlx::query(
        "insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance, carried_over, adjustment)
         select e.company_id, e.id, t.id, 2026, 20, 5, -1 from employee e join leave_type t on t.name = 'Annual'
         where e.id = $1::uuid",
    )
    .bind(&ruth)
    .execute(&pool)
    .await
    .unwrap();
    booked(
        &pool,
        &ruth,
        "Annual",
        "2026-03-02",
        "2026-03-04",
        3,
        "approved",
    )
    .await;
    booked(
        &pool,
        &ruth,
        "Annual",
        "2026-04-06",
        "2026-04-07",
        2,
        "pending",
    )
    .await;
    booked(
        &pool,
        &ruth,
        "Annual",
        "2026-05-04",
        "2026-05-08",
        5,
        "declined",
    )
    .await;
    booked(
        &pool,
        &ruth,
        "Annual",
        "2025-03-03",
        "2025-03-03",
        1,
        "approved",
    )
    .await;
    booked(
        &pool,
        &ruth,
        "Sick",
        "2026-02-02",
        "2026-02-03",
        2,
        "approved",
    )
    .await;

    let mut c = pool.acquire().await.unwrap();
    let now = balances(&mut c, &ruth, 2026).await.unwrap();
    let names: Vec<&str> = now.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Annual", "Sick", "Training", "Unpaid"]);
    let annual = &now[0];
    assert_eq!(annual.left(), Some(21.0), "20 + 5 - 1 - 3");
    assert_eq!(annual.pending, 2.0, "pending shown apart, not taken off");
    let sick = &now[1];
    assert_eq!(sick.left(), None, "an Untracked leave type has no Balance");
    assert_eq!(sick.approved, 2.0, "it only counts days taken");

    // a Leave year with no Allowance row yet starts from the Leave type's
    let next = balances(&mut c, &ruth, 2027).await.unwrap();
    assert_eq!(next[0].left(), Some(20.0));
    assert_eq!(next[2].left(), Some(5.0));
}

/// Leave type `name`'s id.
async fn kind(pool: &PgPool, name: &str) -> String {
    sqlx::query_scalar("select id::text from leave_type where name = $1")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Each stored month of request `id` as (month, days, Unpaid days).
async fn months(pool: &PgPool, id: &str) -> Vec<(String, f64, f64)> {
    sqlx::query_as(
        "select month::text, days::float8, unpaid_days::float8 from leave_request_month
         where request_id = $1::uuid order by month",
    )
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_request_is_counted_split_by_month_and_sent_to_the_manager(pool: PgPool) {
    let (ruth_user, ruth, sam_user, hana) = acme(&pool).await;
    let annual = kind(&pool, "Annual").await;
    let mut c = pool.acquire().await.unwrap();

    let sent = request(
        &mut c,
        &ruth_user,
        &annual,
        "2026-01-19",
        "2026-01-23",
        "Family visit",
        false,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(sent.approver.as_deref(), Some("Hana Kim"));
    let (days, status, approver, note): (f64, String, Option<String>, Option<String>) = sqlx::query_as(
        "select days::float8, status::text, approver_id::text, note from leave_request where id = $1::uuid",
    )
    .bind(&sent.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (days, status.as_str(), approver, note.as_deref()),
        (4.0, "pending", Some(hana), Some("Family visit"))
    );
    assert_eq!(
        months(&pool, &sent.id).await,
        [("2026-01-01".into(), 4.0, 0.0)]
    );
    let history: i64 = sqlx::query_scalar(
        "select count(*) from field_change where entity = 'leave_request' and entity_id = $1::uuid and employee_id = $2::uuid",
    )
    .bind(&sent.id)
    .bind(&ruth)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(history > 0, "the request is in field history");
    let b = balances(&mut c, &ruth, 2026).await.unwrap();
    assert_eq!((b[0].left(), b[0].pending), (Some(20.0), 4.0));

    // overlapping it is refused, naming the request it overlaps
    let again = request(
        &mut c,
        &ruth_user,
        &annual,
        "2026-01-22",
        "2026-01-26",
        "",
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        again.unwrap_err(),
        Refusal::Overlap {
            id: sent.id.clone(),
            start: "2026-01-19".into(),
            end: "2026-01-23".into()
        }
    );

    // no manager on record: it goes to HR
    let sams = request(
        &mut c,
        &sam_user,
        &annual,
        "2026-02-02",
        "2026-02-02",
        "",
        false,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(sams.approver, None);

    // only weekend days: nothing to request
    let weekend = request(
        &mut c,
        &sam_user,
        &annual,
        "2026-01-24",
        "2026-01-25",
        "",
        false,
    )
    .await
    .unwrap();
    assert_eq!(weekend.unwrap_err(), Refusal::NoWorkingDays);
    // a Leave type that isn't one
    let nope = request(
        &mut c,
        &sam_user,
        &ruth,
        "2026-03-02",
        "2026-03-02",
        "",
        false,
    )
    .await
    .unwrap();
    assert_eq!(nope.unwrap_err(), Refusal::NoSuchType);
}

#[sqlx::test(migrations = "../migrations")]
async fn days_beyond_the_balance_go_unpaid_only_when_asked_and_allowed(pool: PgPool) {
    let (ruth_user, ruth, ..) = acme(&pool).await;
    let (annual, training) = (kind(&pool, "Annual").await, kind(&pool, "Training").await);
    sqlx::query(
        "insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance, adjustment)
         select e.company_id, e.id, t.id, 2026, 20, -18 from employee e join leave_type t on t.name = 'Annual'
         where e.id = $1::uuid",
    )
    .bind(&ruth)
    .execute(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();

    // 2 Annual days left, 4 asked: refused until sent as unpaid, then the last 2 are unpaid
    let short = request(
        &mut c,
        &ruth_user,
        &annual,
        "2026-03-02",
        "2026-03-05",
        "",
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        short.unwrap_err(),
        Refusal::Short {
            left: 2.0,
            need: 4,
            as_unpaid: true
        }
    );
    let sent = request(
        &mut c,
        &ruth_user,
        &annual,
        "2026-03-02",
        "2026-03-05",
        "",
        true,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        months(&pool, &sent.id).await,
        [("2026-03-01".into(), 4.0, 2.0)]
    );
    let unpaid: f64 =
        sqlx::query_scalar("select unpaid_days::float8 from leave_request where id = $1::uuid")
            .bind(&sent.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(unpaid, 2.0);
    // only the 2 paid days are spoken for: the Unpaid days don't come off the Balance
    let b = balances(&mut c, &ruth, 2026).await.unwrap();
    assert_eq!((b[0].left(), b[0].pending), (Some(2.0), 2.0));

    // Training blocks instead: 5 a year, 6 asked
    let blocked = request(
        &mut c,
        &ruth_user,
        &training,
        "2026-04-06",
        "2026-04-13",
        "",
        true,
    )
    .await
    .unwrap();
    assert_eq!(
        blocked.unwrap_err(),
        Refusal::Short {
            left: 5.0,
            need: 6,
            as_unpaid: false
        }
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn across_the_new_year_each_leave_year_pays_for_its_own_days(pool: PgPool) {
    let (ruth_user, ruth, ..) = acme(&pool).await;
    let annual = kind(&pool, "Annual").await;
    // 2025 has 1 Annual day left, 2026 the full 20
    sqlx::query(
        "insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance)
         select e.company_id, e.id, t.id, 2025, 1 from employee e join leave_type t on t.name = 'Annual'
         where e.id = $1::uuid",
    )
    .bind(&ruth)
    .execute(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();
    // Mon 29 Dec 2025 – Fri 2 Jan 2026: 3 days in 2025, 2 in 2026
    let sent = request(
        &mut c,
        &ruth_user,
        &annual,
        "2025-12-29",
        "2026-01-02",
        "",
        true,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        months(&pool, &sent.id).await,
        [
            ("2025-12-01".into(), 3.0, 2.0),
            ("2026-01-01".into(), 2.0, 0.0)
        ]
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn untracked_leave_has_no_balance_and_unpaid_kinds_are_all_unpaid(pool: PgPool) {
    let (ruth_user, ..) = acme(&pool).await;
    let (sick, unpaid) = (kind(&pool, "Sick").await, kind(&pool, "Unpaid").await);
    let mut c = pool.acquire().await.unwrap();
    // 10 working days of each, far beyond any Balance
    let s = request(
        &mut c,
        &ruth_user,
        &sick,
        "2026-06-01",
        "2026-06-12",
        "",
        false,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        months(&pool, &s.id).await,
        [("2026-06-01".into(), 10.0, 0.0)]
    );
    let u = request(
        &mut c,
        &ruth_user,
        &unpaid,
        "2026-07-06",
        "2026-07-17",
        "",
        false,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        months(&pool, &u.id).await,
        [("2026-07-01".into(), 10.0, 10.0)]
    );
    // an Untracked leave type counts every day, unpaid or not
    let ruth: String =
        sqlx::query_scalar("select employee_id::text from app_user where id = $1::uuid")
            .bind(&ruth_user)
            .fetch_one(&pool)
            .await
            .unwrap();
    let b = balances(&mut c, &ruth, 2026).await.unwrap();
    assert_eq!((b[1].pending, b[3].pending), (10.0, 10.0));
}

/// Hana's User, the HR admin.
async fn hana_user(pool: &PgPool) -> String {
    sqlx::query_scalar("select id::text from app_user where role = 'hr_admin'")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// User `user` asks for Annual leave from `from` to `to`; the request's id.
async fn annual_leave(pool: &PgPool, user: &str, from: &str, to: &str) -> String {
    let annual = kind(pool, "Annual").await;
    let mut c = pool.acquire().await.unwrap();
    request(&mut c, user, &annual, from, to, "", false)
        .await
        .unwrap()
        .unwrap()
        .id
}

async fn waiting(pool: &PgPool, user: &str) -> Vec<String> {
    let mut c = pool.acquire().await.unwrap();
    app::decide_leave::store::queue(&mut c, user)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.id)
        .collect()
}

#[sqlx::test(migrations = "../migrations")]
async fn leave_waits_on_its_approver_and_hr_has_the_leave_with_no_manager(pool: PgPool) {
    use app::decide_leave::store::{count, decide};
    let (ruth_user, ruth, sam_user, _) = acme(&pool).await;
    let hana_user = hana_user(&pool).await;
    // Ruth, an Employee-role User, becomes Sam's Manager
    sqlx::query("update employee set manager_id = $1::uuid where first_name = 'Sam'")
        .bind(&ruth)
        .execute(&pool)
        .await
        .unwrap();
    let ruths = annual_leave(&pool, &ruth_user, "2026-03-02", "2026-03-03").await;
    let sams = annual_leave(&pool, &sam_user, "2026-03-02", "2026-03-06").await;
    // Hana has no Manager, so her own leave goes to HR
    let hanas = annual_leave(&pool, &hana_user, "2026-04-06", "2026-04-07").await;

    assert_eq!(
        waiting(&pool, &ruth_user).await,
        std::slice::from_ref(&sams),
        "a Manager: their Direct report's leave only"
    );
    assert_eq!(
        waiting(&pool, &hana_user).await,
        [ruths.clone(), hanas],
        "HR: their report's, and the leave with no Manager"
    );
    assert!(waiting(&pool, &sam_user).await.is_empty());
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(count(&mut c, &ruth_user).await.unwrap(), 1);

    // nobody decides leave that waits on someone else
    let not_yours = Err("Only the approver on record can decide this request.".to_owned());
    assert_eq!(
        decide(&mut c, &ruth_user, &ruths, true, "").await.unwrap(),
        not_yours,
        "not her own"
    );
    assert_eq!(
        decide(&mut c, &sam_user, &sams, true, "").await.unwrap(),
        not_yours
    );
    // HR deciding it instead is the Override (#154), in its own test
    let status: String =
        sqlx::query_scalar("select status::text from leave_request where id = $1::uuid")
            .bind(&sams)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(status, "pending");
}

/// The inbox loads its leave together (#225): each request must read as it does on its own, also
/// when one Employee has two in the same Leave year.
#[sqlx::test(migrations = "../migrations")]
async fn the_inbox_shows_each_request_as_its_own_page_does(pool: PgPool) {
    use app::decide_leave::store::{detail, queue};
    let (ruth_user, _, sam_user, _) = acme(&pool).await;
    let hana_user = hana_user(&pool).await;
    let sam: String = sqlx::query_scalar("select id::text from employee where first_name = 'Sam'")
        .fetch_one(&pool)
        .await
        .unwrap();
    booked(
        &pool,
        &sam,
        "Annual",
        "2026-02-02",
        "2026-02-04",
        3,
        "approved",
    )
    .await;
    // one team, so their leave overlaps
    sqlx::raw_sql(
        "insert into department (company_id, name) select id, 'Ops' from company;
         update employee set manager_id = null, department_id = (select id from department)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let asked = [
        annual_leave(&pool, &sam_user, "2026-03-02", "2026-03-06").await,
        annual_leave(&pool, &ruth_user, "2026-03-03", "2026-03-04").await,
        annual_leave(&pool, &sam_user, "2026-05-04", "2026-05-05").await,
        annual_leave(&pool, &sam_user, "2027-05-04", "2027-05-04").await,
    ];
    let mut c = pool.acquire().await.unwrap();
    let inbox = queue(&mut c, &hana_user).await.unwrap();
    let mut alone = Vec::new();
    for id in &asked {
        alone.extend(detail(&mut c, &hana_user, id).await.unwrap());
    }
    assert_eq!(inbox, alone);
    let seen: Vec<_> = inbox
        .iter()
        .map(|r| {
            (
                r.first.as_str(),
                r.balance,
                r.overlap.len(),
                r.history.len(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("Sam", Some((17.0, 12.0, 2026)), 1, 1),
            ("Ruth", Some((20.0, 18.0, 2026)), 1, 1),
            ("Sam", Some((17.0, 15.0, 2026)), 0, 1),
            ("Sam", Some((20.0, 19.0, 2027)), 0, 1),
        ]
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn deciding_writes_history_notifies_the_employee_and_moves_the_balance(pool: PgPool) {
    use app::decide_leave::store::{decide, detail};
    let (ruth_user, ruth, sam_user, hana) = acme(&pool).await;
    let hana_user = hana_user(&pool).await;
    let ruths = annual_leave(&pool, &ruth_user, "2026-03-02", "2026-03-06").await;
    let sams = annual_leave(&pool, &sam_user, "2026-03-05", "2026-03-05").await;
    let mut c = pool.acquire().await.unwrap();

    // S15 before deciding: 20 → 15, and nobody else on Ruth's team is off (Sam has no Manager)
    let r = detail(&mut c, &hana_user, &ruths).await.unwrap().unwrap();
    assert_eq!(
        (r.status.as_str(), r.balance, r.can_decide),
        ("pending", Some((20.0, 15.0, 2026)), true)
    );
    assert!(r.overlap.is_empty());
    assert_eq!(r.history.len(), 1);
    assert!(r.history[0].0.starts_with("Requested by Ruth X"));
    // Sam joins Hana's team: his day off overlaps Ruth's request
    sqlx::query("update employee set manager_id = $1::uuid where first_name = 'Sam'")
        .bind(&hana)
        .execute(&pool)
        .await
        .unwrap();
    let r = detail(&mut c, &hana_user, &ruths).await.unwrap().unwrap();
    assert_eq!(r.overlap.len(), 1);
    assert_eq!(
        (r.overlap[0].0.as_str(), r.overlap[0].2.as_str()),
        ("Sam X", "pending")
    );

    // declining needs a reason, and writes nothing without one
    let no_reason = Err("Couldn't decline: give a reason, which the Employee will see.".to_owned());
    assert_eq!(
        decide(&mut c, &hana_user, &ruths, false, "").await.unwrap(),
        no_reason
    );

    let done = decide(&mut c, &hana_user, &ruths, true, "")
        .await
        .unwrap()
        .unwrap();
    assert!(done.starts_with("Approved Ruth's leave, "), "{done}");
    let b = balances(&mut c, &ruth, 2026).await.unwrap();
    assert_eq!(
        (b[0].left(), b[0].pending),
        (Some(15.0), 0.0),
        "approved days come off the Balance"
    );
    let r = detail(&mut c, &ruth_user, &ruths).await.unwrap().unwrap();
    assert_eq!(
        (r.status.as_str(), r.balance, r.can_decide),
        ("approved", Some((20.0, 15.0, 2026)), false)
    );
    assert!(
        r.history[1].0.starts_with("Approved by Hana Kim"),
        "{:?}",
        r.history
    );
    let again = decide(&mut c, &hana_user, &ruths, false, "No")
        .await
        .unwrap();
    assert_eq!(
        again,
        Err("This request was decided or withdrawn already. Reload to see it now.".to_owned())
    );

    // Sam had no Manager when he sent his, so it stays HR's to decide, with the reason he sees
    decide(&mut c, &hana_user, &sams, false, "Stocktake that day")
        .await
        .unwrap()
        .unwrap();
    let r = detail(&mut c, &sam_user, &sams).await.unwrap().unwrap();
    assert_eq!(
        (r.status.as_str(), r.balance),
        ("declined", None),
        "declined leave takes nothing"
    );
    assert_eq!(r.history[1].0, "Declined by Hana Kim: Stocktake that day");
    // Ruth neither decides nor owns it, so she can't open it
    assert!(detail(&mut c, &ruth_user, &sams).await.unwrap().is_none());

    let notes: Vec<(String, String, String)> = sqlx::query_as(
        "select u.email::text, n.kind, n.body from notification n join app_user u on u.id = n.user_id
         where n.subject_type = 'leave_request' order by n.created_at, u.email",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert_eq!(
        (notes[0].0.as_str(), notes[0].1.as_str()),
        ("Ruth@acme.test", "leave_approved")
    );
    assert!(
        notes[0].2.starts_with("Annual leave, ") && notes[0].2.ends_with(", approved."),
        "{notes:?}"
    );
    assert_eq!(
        (notes[1].0.as_str(), notes[1].1.as_str()),
        ("Sam@acme.test", "leave_declined")
    );
    assert!(
        notes[1].2.ends_with("declined: Stocktake that day"),
        "{notes:?}"
    );
    let history: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "select field, old_value, new_value from field_change
         where entity = 'leave_request' and entity_id = $1::uuid and changed_by = $2::uuid order by id",
    )
    .bind(&sams)
    .bind(&hana_user)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        history,
        [
            (
                "status".into(),
                Some("pending".into()),
                Some("declined".into())
            ),
            (
                "decision_reason".into(),
                None,
                Some("Stocktake that day".into())
            ),
        ]
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn the_team_calendar_shows_managers_their_reports_and_hr_everyone(pool: PgPool) {
    use app::team_leave::store::month;
    let (ruth_user, ruth, sam_user, hana) = acme(&pool).await;
    let hana_user = hana_user(&pool).await;
    // Ruth, an Employee-role User, becomes Sam's Manager; Hana (HR) manages Ruth
    let sam: String = sqlx::query_scalar(
        "update employee set manager_id = $1::uuid where first_name = 'Sam' returning id::text",
    )
    .bind(&ruth)
    .fetch_one(&pool)
    .await
    .unwrap();
    for (e, start, end, status) in [
        (&sam, "2026-01-05", "2026-01-09", "approved"),
        (&sam, "2026-01-26", "2026-02-03", "pending"),
        (&sam, "2026-01-20", "2026-01-20", "declined"),
        (&sam, "2026-02-16", "2026-02-16", "approved"),
        (&ruth, "2026-01-12", "2026-01-13", "approved"),
    ] {
        booked(&pool, e, "Annual", start, end, 1, status).await;
    }
    let mut c = pool.acquire().await.unwrap();
    let names = |cal: &app::team_leave::Calendar| -> Vec<String> {
        cal.people.iter().map(|p| p.name.clone()).collect()
    };

    let mgr = month(&mut c, &ruth_user, "2026-01", "").await.unwrap();
    assert!(mgr.allowed && mgr.teams.is_empty());
    assert_eq!(
        names(&mgr),
        ["Sam X"],
        "a Manager sees only their Direct reports"
    );
    let sams: Vec<(&str, &str, bool)> = mgr.people[0]
        .leave
        .iter()
        .map(|o| (o.start.as_str(), o.end.as_str(), o.pending))
        .collect();
    assert_eq!(
        sams,
        [
            ("2026-01-05", "2026-01-09", false),
            ("2026-01-26", "2026-02-03", true)
        ],
        "pending and approved touching January; not declined, not February's"
    );
    assert_eq!(
        mgr.holidays,
        [("2026-01-19".to_owned(), "MLK Day".to_owned())]
    );
    assert_eq!(mgr.month, "2026-01-01");

    let all = month(&mut c, &hana_user, "2026-01", "").await.unwrap();
    assert_eq!(
        names(&all),
        ["Hana Kim", "Ruth X", "Sam X"],
        "HR sees everyone"
    );
    assert_eq!(
        all.teams,
        [
            (hana.clone(), "Hana Kim".to_owned()),
            (ruth.clone(), "Ruth X".to_owned())
        ]
    );
    let team = month(&mut c, &hana_user, "2026-01", &ruth).await.unwrap();
    assert_eq!(
        (names(&team), team.team.as_str()),
        (vec!["Sam X".to_owned()], ruth.as_str())
    );
    let unknown = month(&mut c, &hana_user, "2026-01", &sam).await.unwrap();
    assert_eq!(
        (names(&unknown).len(), unknown.team.as_str()),
        (3, ""),
        "not a team: everyone"
    );

    let own = month(&mut c, &sam_user, "2026-01", "").await.unwrap();
    assert!(
        !own.allowed && own.people.is_empty(),
        "no Direct reports, no calendar"
    );
    // even naming Ruth's team, a Manager sees nothing past their own reports
    let other = month(&mut c, &ruth_user, "2026-01", &hana).await.unwrap();
    assert_eq!(names(&other), ["Sam X"]);

    let now = month(&mut c, &ruth_user, "next week", "").await.unwrap();
    assert!(
        now.month.len() == 10 && now.month.ends_with("-01"),
        "this month: {}",
        now.month
    );
}

/// Sam reports to Ruth, an Employee-role User, and asks for Annual leave from `from` to `to`.
async fn sams_leave(pool: &PgPool, from: &str, to: &str) -> (String, String, String, String) {
    let (ruth_user, ruth, sam_user, _) = acme(pool).await;
    sqlx::query("update employee set manager_id = $1::uuid where first_name = 'Sam'")
        .bind(&ruth)
        .execute(pool)
        .await
        .unwrap();
    let id = annual_leave(pool, &sam_user, from, to).await;
    (ruth_user, sam_user, hana_user(pool).await, id)
}

/// Each Notification about leave as (whose, kind, body), oldest first.
async fn told(pool: &PgPool) -> Vec<(String, String, String)> {
    sqlx::query_as(
        "select u.email::text, n.kind, n.body from notification n join app_user u on u.id = n.user_id
         where n.subject_type = 'leave_request' order by n.created_at, n.kind",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn hr_decides_instead_of_the_manager_and_both_are_told(pool: PgPool) {
    use app::decide_leave::store::{decide, detail, redate};
    let (ruth_user, sam_user, hana_user, sams) =
        sams_leave(&pool, "2026-03-02", "2026-03-03").await;
    let mut c = pool.acquire().await.unwrap();

    let as_hr = detail(&mut c, &hana_user, &sams).await.unwrap().unwrap();
    assert_eq!(
        (as_hr.can_decide, as_hr.overriding, as_hr.can_redate),
        (true, true, true)
    );
    let as_manager = detail(&mut c, &ruth_user, &sams).await.unwrap().unwrap();
    assert_eq!(
        (
            as_manager.can_decide,
            as_manager.overriding,
            as_manager.can_redate
        ),
        (true, false, false)
    );
    // the approver on record can't change the dates
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(
        redate(
            &mut tx,
            &ruth_user,
            &sams,
            "2026-03-02",
            "2026-03-02",
            "Shorter"
        )
        .await
        .unwrap(),
        Err("Only HR admins can change the dates of leave.".to_owned())
    );
    drop(tx);

    decide(&mut c, &hana_user, &sams, true, "")
        .await
        .unwrap()
        .unwrap();
    let r = detail(&mut c, &sam_user, &sams).await.unwrap().unwrap();
    assert_eq!(
        r.history[1].0,
        "Approved by Hana Kim (HR), instead of Ruth X"
    );
    let notes = told(&pool).await;
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.0 == "Sam@acme.test" && n.1 == "leave_approved"),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.0 == "Ruth@acme.test"
            && n.1 == "leave_overridden"
            && n.2.starts_with("Hana Kim approved Sam's Annual leave")
            && n.2.ends_with("instead of you.")),
        "{notes:?}"
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn hr_changes_the_dates_recounting_days_and_months_or_nothing_changes(pool: PgPool) {
    use app::decide_leave::store::{detail, redate};
    // Mon 26 Jan – Fri 6 Feb 2026: 10 Working days
    let (_, sam_user, hana_user, sams) = sams_leave(&pool, "2026-01-26", "2026-02-06").await;
    annual_leave(&pool, &sam_user, "2026-03-02", "2026-03-03").await;
    let fail = |why: &str| Err(format!("Couldn't change the dates: {why}"));
    let mut tx = pool.begin().await.unwrap();
    let r = |from: &'static str, to: &'static str, why: &'static str| (from, to, why);
    for ((from, to, why), want) in [
        (
            r("2026-01-26", "2026-02-06", "Same"),
            Err("These are the dates already. Choose new ones, or approve it as it is.".to_owned()),
        ),
        (
            r("2026-01-28", "2026-02-03", ""),
            Err("Couldn't change the dates: say why, which the Employee will see.".to_owned()),
        ),
        (
            r("2026-01-31", "2026-02-01", "Weekend"),
            fail("these days are all weekends or holidays."),
        ),
        (
            r("2026-03-03", "2026-03-04", "Clash"),
            fail(&format!(
                "Sam already has leave on {}.",
                app::leave::range("2026-03-02", "2026-03-03", "YYYY-MM-DD")
            )),
        ),
    ] {
        assert_eq!(
            redate(&mut tx, &hana_user, &sams, from, to, why)
                .await
                .unwrap(),
            want
        );
    }
    tx.commit().await.unwrap();
    assert_eq!(
        months(&pool, &sams).await,
        [
            ("2026-01-01".into(), 5.0, 0.0),
            ("2026-02-01".into(), 5.0, 0.0)
        ],
        "a refusal leaves the months as they were"
    );

    // Wed 28 Jan – Tue 3 Feb: 3 + 2 Working days, approved
    let mut tx = pool.begin().await.unwrap();
    let done = redate(
        &mut tx,
        &hana_user,
        &sams,
        "2026-01-28",
        "2026-02-03",
        "Agreed by phone",
    )
    .await
    .unwrap()
    .unwrap();
    tx.commit().await.unwrap();
    let dates = app::leave::range("2026-01-28", "2026-02-03", "YYYY-MM-DD");
    assert_eq!(done, format!("Changed Sam's leave to {dates} and approved"));
    assert_eq!(
        months(&pool, &sams).await,
        [
            ("2026-01-01".into(), 3.0, 0.0),
            ("2026-02-01".into(), 2.0, 0.0)
        ]
    );
    let mut c = pool.acquire().await.unwrap();
    let r = detail(&mut c, &sam_user, &sams).await.unwrap().unwrap();
    assert_eq!(
        (r.status.as_str(), r.days, r.balance),
        ("approved", 5.0, Some((20.0, 15.0, 2026)))
    );
    let was = app::leave::range("2026-01-26", "2026-02-06", "YYYY-MM-DD");
    assert_eq!(
        r.history[1].0,
        format!("Dates changed by Hana Kim from {was} to {dates}: Agreed by phone")
    );
    assert_eq!(
        r.history[2].0,
        "Approved by Hana Kim (HR), instead of Ruth X"
    );
    let notes = told(&pool).await;
    assert!(
        notes.iter().any(|n| n.0 == "Sam@acme.test"
            && n.2 == format!("Annual leave changed to {dates} and approved: Agreed by phone")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.0 == "Ruth@acme.test" && n.1 == "leave_overridden"),
        "{notes:?}"
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn an_employee_withdraws_pending_and_cancels_approved_leave_before_it_starts(pool: PgPool) {
    use app::decide_leave::store::{call_off, count, decide, detail};
    let (ruth_user, sam_user, hana_user, pending) =
        sams_leave(&pool, "2099-03-02", "2099-03-04").await;
    let approved = annual_leave(&pool, &sam_user, "2099-04-06", "2099-04-08").await;
    let started = annual_leave(&pool, &sam_user, "2026-03-09", "2026-03-10").await;
    let other = annual_leave(&pool, &sam_user, "2099-05-04", "2099-05-05").await;
    let mut c = pool.acquire().await.unwrap();
    for id in [&approved, &started] {
        decide(&mut c, &ruth_user, id, true, "")
            .await
            .unwrap()
            .unwrap();
    }
    let sam: String =
        sqlx::query_scalar("select employee_id::text from app_user where id = $1::uuid")
            .bind(&sam_user)
            .fetch_one(&pool)
            .await
            .unwrap();
    let how = |r: Option<app::decide_leave::Request>| r.unwrap().call_off;

    // what S15 offers: Sam and HR may; his Manager may not; started leave can't be
    assert_eq!(
        how(detail(&mut c, &sam_user, &pending).await.unwrap()).as_deref(),
        Some("withdraw")
    );
    assert_eq!(
        how(detail(&mut c, &sam_user, &approved).await.unwrap()).as_deref(),
        Some("cancel")
    );
    assert_eq!(
        how(detail(&mut c, &hana_user, &approved).await.unwrap()).as_deref(),
        Some("cancel")
    );
    assert_eq!(
        how(detail(&mut c, &ruth_user, &approved).await.unwrap()),
        None
    );
    assert_eq!(
        how(detail(&mut c, &sam_user, &started).await.unwrap()),
        None
    );
    assert!(
        call_off(&mut c, &ruth_user, &pending)
            .await
            .unwrap()
            .unwrap_err()
            .starts_with("Only the Employee")
    );
    assert!(
        call_off(&mut c, &sam_user, &started)
            .await
            .unwrap()
            .unwrap_err()
            .contains("has started")
    );

    // Withdraw: Ruth's inbox item goes away
    assert_eq!(count(&mut c, &ruth_user).await.unwrap(), 2);
    let done = call_off(&mut c, &sam_user, &pending)
        .await
        .unwrap()
        .unwrap();
    assert!(done.starts_with("Withdrew your leave"), "{done}");
    assert_eq!(count(&mut c, &ruth_user).await.unwrap(), 1);
    assert!(
        call_off(&mut c, &sam_user, &pending)
            .await
            .unwrap()
            .is_err(),
        "not twice"
    );

    // Cancel: the days return to the Balance, and Ruth is told
    let before = balances(&mut c, &sam, 2099).await.unwrap()[0]
        .left()
        .unwrap();
    call_off(&mut c, &sam_user, &approved)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        balances(&mut c, &sam, 2099).await.unwrap()[0]
            .left()
            .unwrap()
            - before,
        3.0
    );
    // HR withdraws on Sam's behalf: Sam is told
    let by_hr = call_off(&mut c, &hana_user, &other).await.unwrap().unwrap();
    assert!(by_hr.starts_with("Withdrew Sam's leave"), "{by_hr}");

    let statuses: Vec<(String, String, String)> = sqlx::query_as(
        "select old_value, new_value, source::text from field_change
         where entity = 'leave_request' and field = 'status' and old_value is not null
           and new_value in ('withdrawn', 'cancelled') order by changed_at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let s = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
    assert_eq!(
        statuses,
        [
            s("pending", "withdrawn", "self_service"),
            s("approved", "cancelled", "self_service"),
            s("pending", "withdrawn", "manual")
        ]
    );
    let notes = told(&pool).await;
    assert!(
        notes.iter().any(|n| n.0 == "Ruth@acme.test"
            && n.1 == "leave_cancelled"
            && n.2.starts_with("Sam X cancelled their Annual leave")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.0 == "Sam@acme.test"
            && n.1 == "leave_withdrawn"
            && n.2.ends_with("withdrawn by Hana Kim.")),
        "{notes:?}"
    );
    assert!(
        !notes
            .iter()
            .any(|n| n.0 == "Ruth@acme.test" && n.1 == "leave_withdrawn"),
        "{notes:?}"
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn hr_records_leave_for_someone_approved_on_entry_under_e2s_rules(pool: PgPool) {
    let (ruth_user, ruth, ..) = acme(&pool).await;
    let (annual, training) = (kind(&pool, "Annual").await, kind(&pool, "Training").await);
    let (hana_user, sam): (String, String) = sqlx::query_as(
        "select (select id::text from app_user where email = 'hana@acme.test'),
                (select id::text from employee where first_name = 'Sam')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();

    // Hana records Sam's week: approved by her as she enters it, and off his Balance at once
    let sent = record(
        &mut c,
        &hana_user,
        &sam,
        &annual,
        "2026-01-19",
        "2026-01-23",
        "Told me by phone",
        false,
    )
    .await
    .unwrap()
    .unwrap();
    let (status, created_by, decided_by, decided): (String, String, String, bool) = sqlx::query_as(
        "select status::text, created_by::text, decided_by::text, decided_at is not null
         from leave_request where id = $1::uuid",
    )
    .bind(&sent.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (
            status.as_str(),
            created_by.as_str(),
            decided_by.as_str(),
            decided
        ),
        ("approved", hana_user.as_str(), hana_user.as_str(), true)
    );
    assert_eq!(
        months(&pool, &sent.id).await,
        [("2026-01-01".into(), 4.0, 0.0)],
        "MLK Day isn't counted"
    );
    let b = balances(&mut c, &sam, 2026).await.unwrap();
    assert_eq!((b[0].left(), b[0].pending), (Some(16.0), 0.0));
    let history: Vec<(String, String)> = sqlx::query_as(
        "select distinct source::text, changed_by_name from field_change
         where entity = 'leave_request' and entity_id = $1::uuid and employee_id = $2::uuid",
    )
    .bind(&sent.id)
    .bind(&sam)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history, [("manual".to_owned(), "Hana Kim".to_owned())]);

    // the same rules as E2: overlap, no working days, and a Balance that can't overflow
    let again = record(
        &mut c,
        &hana_user,
        &sam,
        &annual,
        "2026-01-22",
        "2026-01-26",
        "",
        false,
    )
    .await
    .unwrap();
    assert!(matches!(again, Err(Refusal::Overlap { .. })), "{again:?}");
    let weekend = record(
        &mut c,
        &hana_user,
        &sam,
        &annual,
        "2026-01-24",
        "2026-01-25",
        "",
        false,
    )
    .await
    .unwrap();
    assert_eq!(weekend.err(), Some(Refusal::NoWorkingDays));
    let long = record(
        &mut c,
        &hana_user,
        &sam,
        &training,
        "2026-03-02",
        "2026-03-09",
        "",
        true,
    )
    .await
    .unwrap();
    assert!(
        matches!(
            long,
            Err(Refusal::Short {
                as_unpaid: false,
                ..
            })
        ),
        "{long:?}"
    );

    // only an HR admin records leave for someone else, and only for a current Employee
    let by_ruth = record(
        &mut c,
        &ruth_user,
        &sam,
        &annual,
        "2026-03-02",
        "2026-03-02",
        "",
        false,
    )
    .await
    .unwrap();
    assert_eq!(by_ruth.err(), Some(Refusal::NotAllowed));
    let own = record(
        &mut c,
        &ruth_user,
        &ruth,
        &annual,
        "2026-03-02",
        "2026-03-02",
        "",
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        own.err(),
        Some(Refusal::NotAllowed),
        "an Employee requests their own instead"
    );
    sqlx::query("update employee set delete_after = '2033-01-01' where id = $1::uuid")
        .bind(&sam)
        .execute(&pool)
        .await
        .unwrap();
    let archived = record(
        &mut c,
        &hana_user,
        &sam,
        &annual,
        "2026-03-02",
        "2026-03-02",
        "",
        false,
    )
    .await
    .unwrap();
    assert_eq!(archived.err(), Some(Refusal::NotAllowed));
}

/// Field history of Employee `e` on S9's Leave, oldest first, as (field, old, new).
async fn leave_history(pool: &PgPool, e: &str) -> Vec<(String, Option<String>, Option<String>)> {
    let mut c = pool.acquire().await.unwrap();
    let mut h: Vec<_> = app::employees::history_of(&mut c, e, true, true, true)
        .await
        .unwrap()
        .events
        .into_iter()
        .filter(|v| v.section == "Leave")
        .map(|v| (v.field, v.old, v.new))
        .collect();
    h.reverse();
    h
}

// #157: a starter's Allowance in their first Leave year is HR's to set, and only that year's
#[sqlx::test(migrations = "../migrations")]
async fn hr_sets_a_starters_allowance_for_their_first_leave_year_only(pool: PgPool) {
    use app::leave::store::first_year_allowance;
    let (ruth_user, ruth, _, _) = acme(&pool).await;
    let (hana_user, annual, sick) = (
        hana_user(&pool).await,
        kind(&pool, "Annual").await,
        kind(&pool, "Sick").await,
    );
    // a starter this Leave year, so the test holds whatever year it runs in
    let y: i32 = sqlx::query_scalar(
        "update employee set start_date = now()::date where id = $1::uuid returning extract(year from start_date)::int",
    )
    .bind(&ruth)
    .fetch_one(&pool)
    .await
    .unwrap();
    let y = i64::from(y);
    let mut c = pool.acquire().await.unwrap();

    first_year_allowance(&mut c, &hana_user, &ruth, &annual, "15")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        balances(&mut c, &ruth, y).await.unwrap()[0].allowance,
        Some(15.0)
    );
    assert_eq!(
        balances(&mut c, &ruth, y + 1).await.unwrap()[0].allowance,
        Some(20.0),
        "later years keep the type's"
    );
    first_year_allowance(&mut c, &hana_user, &ruth, &annual, "16.5")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        leave_history(&pool, &ruth).await,
        [
            (
                format!("Annual allowance {y}"),
                Some("20".to_owned()),
                Some("15".to_owned())
            ),
            (
                format!("Annual allowance {y}"),
                Some("15".to_owned()),
                Some("16.5".to_owned())
            ),
        ]
    );

    // refused: not HR, an Untracked type, not a number, and anyone past their first Leave year
    let sam: String = sqlx::query_scalar("select id::text from employee where first_name = 'Sam'")
        .fetch_one(&pool)
        .await
        .unwrap();
    for (user, who, k, days) in [
        (&ruth_user, &ruth, &annual, "30"),
        (&hana_user, &ruth, &sick, "5"),
        (&hana_user, &ruth, &annual, "lots"),
        (&hana_user, &ruth, &annual, ""),
        (&hana_user, &sam, &annual, "15"),
    ] {
        let r = first_year_allowance(&mut c, user, who, k, days)
            .await
            .unwrap();
        assert!(r.is_err(), "{who} {k} {days}: {r:?}");
    }
    assert_eq!(
        balances(&mut c, &ruth, y).await.unwrap()[0].allowance,
        Some(16.5)
    );
    assert_eq!(
        balances(&mut c, &sam, 2024).await.unwrap()[0].allowance,
        Some(20.0)
    );
    assert_eq!(
        balances(&mut c, &sam, y).await.unwrap()[0].allowance,
        Some(20.0)
    );
}

// #157: an Adjustment adds to or takes off a Balance, always with a reason, and shows in history
#[sqlx::test(migrations = "../migrations")]
async fn an_adjustment_needs_a_reason_adds_up_and_shows_in_field_history(pool: PgPool) {
    use app::leave::store::adjust;
    let (ruth_user, ruth, ..) = acme(&pool).await;
    let (hana_user, annual, sick) = (
        hana_user(&pool).await,
        kind(&pool, "Annual").await,
        kind(&pool, "Sick").await,
    );
    let mut c = pool.acquire().await.unwrap();

    adjust(
        &mut c,
        &hana_user,
        &ruth,
        &annual,
        2026,
        "+2",
        "Worked the Christmas party",
    )
    .await
    .unwrap()
    .unwrap();
    adjust(
        &mut c,
        &hana_user,
        &ruth,
        &annual,
        2026,
        "−0.5",
        "Left early on 3 March",
    )
    .await
    .unwrap()
    .unwrap();
    let b = &balances(&mut c, &ruth, 2026).await.unwrap()[0];
    assert_eq!((b.adjustment, b.left()), (1.5, Some(21.5)), "20 + 2 − 0.5");
    assert_eq!(
        balances(&mut c, &ruth, 2027).await.unwrap()[0].adjustment,
        0.0,
        "one Leave year only"
    );
    let s = |v: &str| Some(v.to_owned());
    assert_eq!(
        leave_history(&pool, &ruth).await,
        [
            ("Annual adjustment 2026".to_owned(), s("0"), s("2")),
            (
                "Annual adjustment reason 2026".to_owned(),
                None,
                s("Worked the Christmas party")
            ),
            ("Annual adjustment 2026".to_owned(), s("2"), s("1.5")),
            (
                "Annual adjustment reason 2026".to_owned(),
                None,
                s("Left early on 3 March")
            ),
        ]
    );

    // refused: no reason, not HR, an Untracked type, not a number, nothing to add
    for (user, k, by, why) in [
        (&hana_user, &annual, "1", "  "),
        (&ruth_user, &annual, "5", "Because"),
        (&hana_user, &sick, "1", "Because"),
        (&hana_user, &annual, "one", "Because"),
        (&hana_user, &annual, "0", "Because"),
    ] {
        let r = adjust(&mut c, user, &ruth, k, 2026, by, why).await.unwrap();
        assert!(r.is_err(), "{k} {by} {why:?}: {r:?}");
    }
    assert_eq!(
        balances(&mut c, &ruth, 2026).await.unwrap()[0].adjustment,
        1.5
    );
}

// #157, TRD §6: a Rehire's Balances start fresh, with nothing from the earlier employment
#[sqlx::test(migrations = "../migrations")]
async fn a_rehires_balances_start_fresh(pool: PgPool) {
    use app::leave::store::adjust;
    let (_, ruth, ..) = acme(&pool).await;
    let (hana_user, annual) = (hana_user(&pool).await, kind(&pool, "Annual").await);
    let mut c = pool.acquire().await.unwrap();
    adjust(&mut c, &hana_user, &ruth, &annual, 2026, "3", "Overtime")
        .await
        .unwrap()
        .unwrap();
    booked(
        &pool,
        &ruth,
        "Annual",
        "2026-03-02",
        "2026-03-04",
        3,
        "approved",
    )
    .await;
    let again: String = sqlx::query_scalar(
        "with old as (update employee set end_date = '2026-06-30', delete_after = now() + interval '6 years'
                      where id = $1::uuid returning company_id, first_name, last_name, id)
         insert into employee (company_id, first_name, last_name, work_email, start_date, previous_employee_id)
         select company_id, first_name, last_name, 'ruth2@acme.test', '2026-09-01', id from old returning id::text",
    )
    .bind(&ruth)
    .fetch_one(&pool)
    .await
    .unwrap();
    let b = &balances(&mut c, &again, 2026).await.unwrap()[0];
    assert_eq!((b.adjustment, b.approved, b.left()), (0.0, 0.0, Some(20.0)));
}

// #158: on a new Leave year, unused days of a carry-over Leave type become its Carried over
#[sqlx::test(migrations = "../migrations")]
async fn carry_over_moves_last_years_unused_days_into_the_new_leave_year(pool: PgPool) {
    use app::leave::store::carry_over;
    let (_, ruth, ..) = acme(&pool).await;
    let hana_user = hana_user(&pool).await;
    let annual = kind(&pool, "Annual").await;
    let mut c = pool.acquire().await.unwrap();
    app::leave::store::adjust(&mut c, &hana_user, &ruth, &annual, 2026, "-1", "Left early")
        .await
        .unwrap()
        .unwrap();
    booked(
        &pool,
        &ruth,
        "Annual",
        "2026-03-02",
        "2026-03-04",
        3,
        "approved",
    )
    .await;
    booked(
        &pool,
        &ruth,
        "Annual",
        "2026-04-06",
        "2026-04-07",
        2,
        "pending",
    )
    .await;
    booked(
        &pool,
        &ruth,
        "Training",
        "2026-05-04",
        "2026-05-05",
        2,
        "approved",
    )
    .await;
    // a starter in 2027 had no 2026 to carry from
    let new: String = sqlx::query_scalar(
        "insert into employee (company_id, first_name, last_name, work_email, start_date)
         select company_id, 'Nia', 'X', 'nia@acme.test', '2027-01-04' from employee where id = $1::uuid returning id::text",
    )
    .bind(&ruth)
    .fetch_one(&pool)
    .await
    .unwrap();

    // the clock crosses 1 January 2027
    carry_over(&mut c, 2027).await.unwrap();
    let b = balances(&mut c, &ruth, 2027).await.unwrap();
    assert_eq!(
        (b[0].carried_over, b[0].left()),
        (16.0, Some(36.0)),
        "Annual: 20 − 1 − 3 carried; pending isn't used"
    );
    assert_eq!(b[2].carried_over, 0.0, "Training doesn't carry over");
    assert_eq!(b[1].carried_over, 0.0, "Sick is Untracked");
    assert_eq!(
        balances(&mut c, &new, 2027).await.unwrap()[0].carried_over,
        0.0
    );
    let s = |v: &str| Some(v.to_owned());
    let carried = |h: Vec<(String, Option<String>, Option<String>)>| -> Vec<_> {
        h.into_iter().filter(|r| r.0.contains("carried")).collect()
    };
    assert_eq!(
        carried(leave_history(&pool, &ruth).await),
        [("Annual carried over 2027".to_owned(), s("0"), s("16"))]
    );
    let source: Vec<String> = sqlx::query_scalar(
        "select source::text from field_change where field like 'carried_over%' and employee_id = $1::uuid",
    )
    .bind(&ruth)
    .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(source, ["system"]);

    // safe to repeat: nothing new
    carry_over(&mut c, 2027).await.unwrap();
    assert_eq!(carried(leave_history(&pool, &ruth).await).len(), 1);

    // 2026 leave approved after the turn of the year is taken off next round
    sqlx::query("update leave_request set status = 'approved' where status = 'pending'")
        .execute(&pool)
        .await
        .unwrap();
    carry_over(&mut c, 2027).await.unwrap();
    assert_eq!(
        balances(&mut c, &ruth, 2027).await.unwrap()[0].carried_over,
        14.0
    );
    assert_eq!(
        carried(leave_history(&pool, &ruth).await).last(),
        Some(&("Annual carried over 2027".to_owned(), s("16"), s("14")))
    );
}

// #159: pending leave whose approver's login is disabled goes to HR, flagged; decided leave stays
#[sqlx::test(migrations = "../migrations")]
async fn pending_leave_of_a_disabled_approver_goes_to_hr_flagged(pool: PgPool) {
    use app::decide_leave::store::{count, detail};
    let (ruth_user, ruth, sam_user, _) = acme(&pool).await;
    let hana_user = hana_user(&pool).await;
    sqlx::query("update employee set manager_id = $1::uuid where first_name = 'Sam'")
        .bind(&ruth)
        .execute(&pool)
        .await
        .unwrap();
    let sams = annual_leave(&pool, &sam_user, "2026-03-02", "2026-03-06").await;
    let decided = annual_leave(&pool, &sam_user, "2026-05-04", "2026-05-04").await;
    sqlx::query("update leave_request set status = 'approved', decided_by = $2::uuid, decided_at = now() where id = $1::uuid")
        .bind(&decided)
        .bind(&ruth_user)
        .execute(&pool)
        .await
        .unwrap();
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(
        waiting(&pool, &ruth_user).await,
        std::slice::from_ref(&sams)
    );
    assert!(waiting(&pool, &hana_user).await.is_empty());
    assert!(
        !detail(&mut c, &hana_user, &sams)
            .await
            .unwrap()
            .unwrap()
            .approver_disabled
    );

    // offboarding (M7) will disable it; here, SQL
    sqlx::query("update app_user set disabled_at = now() where id = $1::uuid")
        .bind(&ruth_user)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        waiting(&pool, &hana_user).await,
        std::slice::from_ref(&sams),
        "HR has it now"
    );
    assert_eq!(count(&mut c, &hana_user).await.unwrap(), 1);
    assert!(
        waiting(&pool, &ruth_user).await.is_empty(),
        "not the disabled approver's any more"
    );
    assert_eq!(count(&mut c, &ruth_user).await.unwrap(), 0);
    let r = detail(&mut c, &hana_user, &sams).await.unwrap().unwrap();
    assert!(r.approver_disabled, "flagged with why");
    assert_eq!(
        r.approver.as_deref(),
        Some("Ruth X"),
        "still names the approver on record"
    );

    // decided leave is untouched
    let (status, approver): (String, String) = sqlx::query_as(
        "select status::text, approver_id::text from leave_request where id = $1::uuid",
    )
    .bind(&decided)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (status.as_str(), approver.as_str()),
        ("approved", ruth.as_str())
    );
}
