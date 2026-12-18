#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// M7 archived Employees (#205): every edit refused on the server, and HR can still read them.
use app::decide_leave::store::{call_off, decide, detail, redate};
use app::documents::expiring;
use app::employees::{
    change_contact, pay, profile, reveal_pay, save, save_contact, save_sensitive,
};
use app::leave::store::{adjust, first_year_allowance, record};
use app::offboard::store::deletions;
use sqlx::PgPool;
use std::collections::BTreeMap;

/// Acme: Hana (HR admin), and Dan, archived yesterday, with pay, a contact, a Document, pending
/// leave (2) and approved leave (5) from before he left, and a Proposed change never decided.
async fn acme(pool: &PgPool) {
    sqlx::raw_sql(
        "insert into company (name) values ('Acme');
         insert into leave_type (company_id, name, paid, yearly_allowance) select id, 'Annual', true, 20 from company;
         insert into document_kind (company_id, name, sensitive) select id, 'Letter', false from company;
         insert into employee (company_id, first_name, last_name, work_email, start_date)
         select c.id, n, 'X', n || '@acme.test', '2024-01-01' from company c, unnest('{Hana,Dan}'::text[]) n;
         insert into app_user (company_id, employee_id, email, role)
         select company_id, id, work_email, case first_name when 'Hana' then 'hr_admin' else 'employee' end::user_role from employee;
         insert into pay_rate (company_id, employee_id, amount, frequency, effective_date)
         select company_id, id, 3000, 'monthly', '2024-01-01' from employee where first_name = 'Dan';
         insert into emergency_contact (company_id, employee_id, name, phone)
         select company_id, id, 'Mia', '555' from employee where first_name = 'Dan';
         insert into document (company_id, employee_id, kind_id, filename, mime_type, size_bytes, storage_key)
         select e.company_id, e.id, k.id, 'a.pdf', 'application/pdf', 9, 'k1' from employee e, document_kind k where e.first_name = 'Dan';
         insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days, status)
         select e.company_id, e.id, t.id, current_date - n, current_date - n, 1, s::leave_status
         from employee e, leave_type t, (values (2, 'pending'), (5, 'approved')) v(n, s) where e.first_name = 'Dan';
         insert into change_request (company_id, employee_id, status, submitted_at)
         select company_id, id, 'pending', now() from employee where first_name = 'Dan';
         insert into change_request_item (company_id, request_id, field, new_value)
         select company_id, id, 'phone', '123' from change_request;
         update employee set end_date = current_date - 1, delete_after = current_date + 2000, offboard_reason = 'Retired' where first_name = 'Dan';
         update app_user set disabled_at = now() where email = 'Dan@acme.test'",
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn one(pool: &PgPool, sql: &'static str) -> String {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn every_edit_to_an_archived_employee_is_refused(pool: PgPool) {
    acme(&pool).await;
    let hana = one(
        &pool,
        "select id::text from app_user where role = 'hr_admin'",
    )
    .await;
    let dan = one(
        &pool,
        "select id::text from employee where first_name = 'Dan'",
    )
    .await;
    let contact = one(&pool, "select id::text from emergency_contact").await;
    let kind = one(&pool, "select id::text from document_kind").await;
    let leave = one(&pool, "select id::text from leave_type").await;
    let approved = one(
        &pool,
        "select id::text from leave_request where status = 'approved'",
    )
    .await;
    let pending = one(
        &pool,
        "select id::text from leave_request where status = 'pending'",
    )
    .await;
    let item = one(&pool, "select id::text from change_request_item").await;
    let today = one(&pool, "select current_date::text").await;
    const ALL: &str = "select md5((select string_agg(e::text, '' order by id) from employee e)
        || (select string_agg(x::text, '' order by id) from leave_request x) || (select string_agg(x::text, '') from emergency_contact x)
        || (select string_agg(x::text, '') from change_request_item x) || (select count(*) from document)
        || (select count(*) from field_change) || (select count(*) from leave_allowance)
        || (select count(*) from employee_sensitive) || (select count(*) from ask) || (select count(*) from invite))";
    let before = one(&pool, ALL).await;

    let mut c = pool.acquire().await.unwrap();
    let typed = |k: &str, v: &str| BTreeMap::from([(k.to_owned(), v.to_owned())]);
    let none = BTreeMap::new();
    let c = &mut *c;
    let refused = [
        (
            "job",
            save(
                c,
                &hana,
                &dan,
                "job",
                1,
                &typed("job_title", "Lead"),
                &none,
                true,
            )
            .await
            .unwrap()
            .is_err(),
        ),
        (
            "bank",
            save_sensitive(c, &hana, &dan, &typed("bank_name", "B"))
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "contact",
            save_contact(c, &hana, &dan, "", ["N", "", "1"])
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "contact removed",
            change_contact(c, &hana, &dan, &contact, "remove", None)
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "document",
            app::documents::add(
                c,
                &hana,
                &dan,
                &kind,
                "",
                "b.pdf",
                "application/pdf",
                9,
                "k2",
            )
            .await
            .unwrap()
            .is_err(),
        ),
        (
            "ask",
            app::ask::store::ask(c, &hana, &dan, "phone", "")
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "invite",
            app::invites::issue(c, &hana, &dan).await.unwrap().is_err(),
        ),
        (
            "leave recorded",
            record(c, &hana, &dan, &leave, &today, &today, "", false)
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "balance",
            adjust(c, &hana, &dan, &leave, 2026, "2", "x")
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "allowance",
            first_year_allowance(c, &hana, &dan, &leave, "9")
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "leave dates",
            redate(c, &hana, &approved, "2025-01-06", "2025-01-06", "x")
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "leave called off",
            call_off(c, &hana, &pending).await.unwrap().is_err(),
        ),
        (
            "offboard",
            app::offboard::store::offboard(c, &hana, &dan, &today, "Retired", "", &none)
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "offboard cancelled",
            app::offboard::store::cancel(c, &hana, &dan)
                .await
                .unwrap()
                .is_err(),
        ),
        (
            "proposed change",
            !matches!(
                app::decide::decide(c, &hana, &item, "approve", "", true)
                    .await
                    .unwrap(),
                Some(Ok(_))
            ),
        ),
    ];
    for (what, r) in refused {
        assert!(r, "{what} was allowed");
    }
    assert_eq!(one(&pool, ALL).await, before);

    // nothing HR can't act on is offered: not the dates, nor the change in the inbox
    let shown = detail(c, &hana, &approved).await.unwrap().unwrap();
    assert!(!shown.can_redate && shown.call_off.is_none());
    assert_eq!(app::decide::count(c, &hana).await.unwrap(), Some(0));
    assert!(
        app::decide::pending(c, &hana)
            .await
            .unwrap()
            .unwrap()
            .is_empty()
    );
    // but leave still waiting when they left is decided, or their last Pay period stays flagged
    decide(c, &hana, &pending, true, "").await.unwrap().unwrap();
}

#[sqlx::test(migrations = "../migrations")]
async fn hr_still_reads_an_archived_employee(pool: PgPool) {
    acme(&pool).await;
    let hana = one(
        &pool,
        "select id::text from app_user where role = 'hr_admin'",
    )
    .await;
    let dan = one(
        &pool,
        "select id::text from employee where first_name = 'Dan'",
    )
    .await;
    let mut c = pool.acquire().await.unwrap();
    let (_, r) = profile(&mut c, &dan).await.unwrap().unwrap();
    let days = one(
        &pool,
        "select (current_date - 1) || ' ' || (current_date + 2000)",
    )
    .await;
    let (last, deleted) = r.archived.unwrap();
    assert_eq!(format!("{last} {deleted}"), days);
    let hana_employee = one(
        &pool,
        "select id::text from employee where first_name = 'Hana'",
    )
    .await;
    let (_, current) = profile(&mut c, &hana_employee).await.unwrap().unwrap();
    assert!(current.archived.is_none());

    assert_eq!(pay(&mut c, &dan).await.unwrap().len(), 1);
    assert!(reveal_pay(&mut c, &hana, &dan).await.unwrap().is_some());
    let docs = app::documents::list(&mut c, &hana, &dan).await.unwrap();
    assert_eq!(docs.unwrap().len(), 1);
    assert!(
        app::documents::kinds(&mut c, &hana, &dan)
            .await
            .unwrap()
            .is_none()
    );
    // their copy of the data (#116) still downloads, with the Document in it
    let zip = app::account::export_archived(&mut c, &hana, &dan)
        .await
        .unwrap();
    assert_eq!(zip.unwrap().documents.len(), 1);

    // nobody is their Manager any more, so no one but HR reads them
    sqlx::raw_sql(
        "insert into employee (company_id, first_name, last_name, work_email, start_date) select id, 'Ben', 'X', 'ben@acme.test', '2024-01-01' from company;
         insert into app_user (company_id, employee_id, email, role) select company_id, id, work_email, 'employee' from employee where first_name = 'Ben';
         update employee set manager_id = (select id from employee where first_name = 'Ben') where first_name = 'Dan'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(profile(&mut c, &dan).await.unwrap().unwrap().0.is_none());
}

#[sqlx::test(migrations = "../migrations")]
async fn hr_is_told_of_a_purge_from_30_days_before_and_no_one_else_is(pool: PgPool) {
    acme(&pool).await;
    let user = async |role: &'static str| -> String {
        sqlx::query_scalar("select id::text from app_user where role::text = $1")
            .bind(role)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let (hana, dan) = (user("hr_admin").await, user("employee").await);
    let mut c = pool.acquire().await.unwrap();
    for (days, told) in [(31, None), (30, Some(30)), (1, Some(1)), (0, Some(0))] {
        sqlx::query("update employee set delete_after = (now() at time zone 'UTC')::date + $1 where first_name = 'Dan'")
            .bind(days)
            .execute(&pool)
            .await
            .unwrap();
        let got = deletions(&mut c, &hana).await.unwrap().unwrap();
        let got: Vec<_> = got.iter().map(|d| (d.who.as_str(), d.days_left)).collect();
        assert_eq!(
            got,
            told.map(|n| ("Dan X", n)).into_iter().collect::<Vec<_>>()
        );
    }
    assert!(deletions(&mut c, &dan).await.unwrap().is_none());
}

#[sqlx::test(migrations = "../migrations")]
async fn hr_is_reminded_of_a_document_from_30_days_before_it_expires_but_not_an_archived_employees(
    pool: PgPool,
) {
    acme(&pool).await;
    // Hana's own Document counts; archived Dan's, expiring in 5 days, never does
    sqlx::raw_sql(
        "insert into document (company_id, employee_id, kind_id, filename, mime_type, size_bytes, storage_key)
         select e.company_id, e.id, k.id, 'visa.pdf', 'application/pdf', 9, 'k2' from employee e, document_kind k where e.first_name = 'Hana';
         update document set expires_on = (now() at time zone 'UTC')::date + 5 where storage_key = 'k1'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let hana = one(
        &pool,
        "select id::text from app_user where role = 'hr_admin'",
    )
    .await;
    let dan = one(
        &pool,
        "select id::text from app_user where role = 'employee'",
    )
    .await;
    let mut c = pool.acquire().await.unwrap();
    for (days, told) in [
        (31, None),
        (30, Some(30)),
        (7, Some(7)),
        (0, Some(0)),
        (-1, None),
    ] {
        sqlx::query("update document set expires_on = (now() at time zone 'UTC')::date + $1 where storage_key = 'k2'")
            .bind(days)
            .execute(&pool)
            .await
            .unwrap();
        let got = expiring(&mut c, &hana).await.unwrap().unwrap();
        let got: Vec<_> = got
            .iter()
            .map(|d| (d.who.as_str(), d.filename.as_str(), d.days_left))
            .collect();
        assert_eq!(
            got,
            told.map(|n| ("Hana X", "visa.pdf", n))
                .into_iter()
                .collect::<Vec<_>>(),
            "{days} days"
        );
    }
    assert!(expiring(&mut c, &dan).await.unwrap().is_none());
}
