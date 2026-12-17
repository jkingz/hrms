#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// Adding an Employee (S11, #67), editing S9 in place (#69), revealing pay (#70), Rehires (#78) and
// adding a pay rate (#71), Bank and ID and Emergency contacts (#72), Documents (#73): what one save writes, and what
// it refuses with nothing written.
use app::documents;
use app::employees::{
    FULL, NewEmployee, add, add_rate, change_contact, contacts, directory, history_of, missing,
    pay, previously, profile, recent, reveal_pay, reveal_sensitive, save, save_contact,
    save_sensitive, sensitive, stamps,
};
use sqlx::PgPool;
use std::collections::BTreeMap;

/// A Company with one Employee, Hana Rao, who is its HR admin; returns her User id.
async fn hr(pool: &PgPool) -> String {
    sqlx::query_scalar(
        "with c as (insert into company (name) values ('Acme') returning id),
              e as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                    select id, 'Hana', 'Rao', 'hana@acme.test', '2025-01-01' from c
                    returning id, company_id)
         insert into app_user (company_id, employee_id, email, role)
         select company_id, id, 'hana@acme.test', 'hr_admin' from e returning id::text",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

fn ruth() -> NewEmployee {
    NewEmployee {
        first_name: " Ruth ".into(),
        last_name: "Alvarez".into(),
        work_email: "ruth@acme.test".into(),
        job_title: String::new(),
        department_id: String::new(),
        manager_id: String::new(),
        start_date: "2026-01-05".into(),
        employment_type: "full_time".into(),
        pay: "3,900.00".into(),
        pay_from: String::new(),
    }
}

/// How many Employees, Pay rates and Field history rows there are.
async fn rows(pool: &PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "select (select count(*) from employee), (select count(*) from pay_rate),
                (select count(*) from field_change)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn an_add_writes_the_employee_their_pay_and_a_history_row_per_value(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let (name, pay, from): (String, String, String) = sqlx::query_as(
        "select e.first_name, p.amount::text, p.effective_date::text
         from employee e join pay_rate p on p.employee_id = e.id where e.id::text = $1",
    )
    .bind(&id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (name.as_str(), pay.as_str(), from.as_str()),
        ("Ruth", "3900.00", "2026-01-05")
    );
    let history: Vec<(String, Option<String>, String)> = sqlx::query_as(
        "select entity || '.' || field, new_value, changed_by_name from field_change
         where employee_id::text = $1 order by id",
    )
    .bind(&id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let fields: Vec<&str> = history.iter().map(|(f, ..)| f.as_str()).collect();
    assert_eq!(
        fields,
        [
            "employee.first_name",
            "employee.last_name",
            "employee.work_email",
            "employee.start_date",
            "employee.employment_type",
            "pay_rate.amount",
            "pay_rate.frequency",
            "pay_rate.effective_date",
        ]
    );
    assert!(history.iter().all(|(.., by)| by == "Hana Rao"));
}

#[sqlx::test(migrations = "../migrations")]
async fn every_problem_comes_back_at_once_and_nothing_is_written(pool: PgPool) {
    let user = hr(&pool).await;
    let hana: String = sqlx::query_scalar("select id::text from employee")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut c = pool.acquire().await.unwrap();
    let new = NewEmployee {
        work_email: "HANA@acme.test".into(),
        start_date: String::new(),
        employment_type: "intern".into(),
        pay: "3.900,00".into(),
        ..ruth()
    };
    let refused = add(&mut c, &user, new).await.unwrap().unwrap_err();
    assert_eq!(
        refused,
        format!("start_date\nemployment_type\npay\ntaken {hana} Hana Rao")
    );
    let pay_first = NewEmployee {
        pay_from: "2025-12-31".into(),
        ..ruth()
    };
    assert_eq!(
        add(&mut c, &user, pay_first).await.unwrap().unwrap_err(),
        "pay_from"
    );
    assert_eq!(rows(&pool).await, (1, 0, 0));
}

#[sqlx::test(migrations = "../migrations")]
async fn a_company_with_200_current_employees_adds_no_more(pool: PgPool) {
    let user = hr(&pool).await;
    sqlx::query(
        "insert into employee (company_id, first_name, last_name, work_email, start_date)
         select company_id, 'P', n::text, n || '@acme.test', '2025-01-01'
         from app_user, generate_series(1, 199) n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(add(&mut c, &user, ruth()).await.unwrap().unwrap_err(), FULL);
    // someone archived no longer counts
    sqlx::query("update employee set end_date = '2025-06-30', delete_after = '2031-06-30' where last_name = '1'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(add(&mut c, &user, ruth()).await.unwrap().is_ok());
}

#[sqlx::test(migrations = "../migrations")]
async fn the_directory_reads_each_employment_status_from_the_dates(pool: PgPool) {
    hr(&pool).await;
    // Hana (employed, set up above) manages everyone; dates are relative to today
    sqlx::query(
        "insert into employee (company_id, first_name, last_name, work_email, start_date, end_date, manager_id)
         select company_id, f, 'Lee', f || '@acme.test', current_date + s, current_date + e, id
         from employee, (values ('Abe', 30, null), ('Bo', -300, 5), ('Cy', -300, -2))
                        as v (f, s, e)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();
    let rows: Vec<(String, Option<String>, String)> = directory(&mut c, true, "")
        .await
        .unwrap()
        .into_iter()
        .map(|(_, name, .., manager, status, _)| (name, manager, status))
        .collect();
    let hana = || Some("Hana Rao".to_owned());
    assert_eq!(
        rows,
        [
            ("Abe Lee".to_owned(), hana(), "upcoming".to_owned()),
            ("Bo Lee".to_owned(), hana(), "leaving".to_owned()),
            ("Hana Rao".to_owned(), None, "employed".to_owned()),
            ("Cy Lee".to_owned(), hana(), "archived".to_owned()),
        ]
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn a_complete_employee_sorts_after_incomplete_ones_and_missing_names_what_is_absent(
    pool: PgPool,
) {
    hr(&pool).await;
    // Zed has all 11 items; Hana (set up above) has none; Cy is archived, so never incomplete
    sqlx::query("insert into department (company_id, name) select id, 'Eng' from company")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "with z as (insert into employee (company_id, first_name, last_name, work_email, start_date,
                        job_title, department_id, employment_type, phone, address, date_of_birth)
                    select c.id, 'Zed', 'Lee', 'zed@acme.test', '2025-01-01', 'Dev', d.id, 'full_time',
                           '1', 'Here', '1990-01-01'
                    from company c, department d
                    returning id, company_id),
              p as (insert into pay_rate (company_id, employee_id, amount, frequency, effective_date)
                    select company_id, id, 1, 'monthly', '2025-01-01' from z),
              s as (insert into employee_sensitive (company_id, employee_id, bank_account_number, national_id, tax_id)
                    select company_id, id, '1', '2', '3' from z)
         insert into emergency_contact (company_id, employee_id, name, phone)
         select company_id, id, 'Kin', '1' from z",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into employee (company_id, first_name, last_name, work_email, start_date, end_date)
         select id, 'Cy', 'Lee', 'cy@acme.test', '2024-01-01', '2024-06-01' from company",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();
    let rows: Vec<(String, bool)> = directory(&mut c, true, "")
        .await
        .unwrap()
        .into_iter()
        .map(|(_, name, .., incomplete)| (name, incomplete))
        .collect();
    assert_eq!(
        rows,
        [
            ("Hana Rao".to_owned(), true),
            ("Cy Lee".to_owned(), false),
            ("Zed Lee".to_owned(), false)
        ]
    );
    let id = |first: &'static str| {
        sqlx::query_scalar::<_, String>("select id::text from employee where first_name = $1")
            .bind(first)
            .fetch_one(&pool)
    };
    assert_eq!(
        missing(&mut c, &id("Zed").await.unwrap()).await.unwrap(),
        Some(vec![])
    );
    assert_eq!(
        missing(&mut c, &id("Cy").await.unwrap()).await.unwrap(),
        None
    );
    // a change counts only after the record was created (an add writes its rows at creation)
    sqlx::query("update employee set created_at = now() - interval '30 days'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "insert into field_change (company_id, employee_id, entity, field, source, changed_at)
         select company_id, id, 'employee', f, 'manual', now() - ago
         from employee, (values ('phone', '1 day'::interval), ('address', '10 days')) v (f, ago)
         where first_name = 'Zed'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        recent(&mut c, &id("Zed").await.unwrap()).await.unwrap(),
        ["phone"]
    );
    let hana = missing(&mut c, &id("Hana").await.unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(hana.len(), 11);
    assert_eq!(hana[0], "Job title");
}

#[sqlx::test(migrations = "../migrations")]
async fn a_manager_lists_only_their_direct_reports_and_never_as_incomplete(pool: PgPool) {
    hr(&pool).await;
    sqlx::query(
        "with m as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                    select company_id, 'Mia', 'Ward', 'mia@acme.test', '2025-01-01' from employee returning company_id, id)
         insert into employee (company_id, first_name, last_name, work_email, start_date, manager_id)
         select company_id, f, 'Lee', f || '@acme.test', '2025-01-01', case f when 'Sam' then id end
         from m, (values ('Sam'), ('Kim')) v (f)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mia: String = sqlx::query_scalar("select id::text from employee where first_name = 'Mia'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut c = pool.acquire().await.unwrap();
    let rows = directory(&mut c, false, &mia).await.unwrap();
    // Sam only (not Kim, not Mia, not Hana), and nothing says what is missing
    assert_eq!(
        rows.iter().map(|r| (r.1.as_str(), r.7)).collect::<Vec<_>>(),
        [("Sam Lee", false)]
    );
    // someone with no reports sees no one
    let sam: String = sqlx::query_scalar("select id::text from employee where first_name = 'Sam'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(directory(&mut c, false, &sam).await.unwrap().is_empty());
}

/// A form's fields, from (field, value) pairs.
fn form(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(f, v)| ((*f).to_owned(), (*v).to_owned()))
        .collect()
}

/// Ruth's Personal section as it opens, at version 1, and her id.
async fn ruth_added(pool: &PgPool, user: &str) -> (String, BTreeMap<String, String>) {
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, user, ruth()).await.unwrap().unwrap();
    let opened = form(&[
        ("first_name", "Ruth"),
        ("last_name", "Alvarez"),
        ("phone", ""),
        ("date_of_birth", ""),
        ("personal_email", ""),
        ("address", ""),
    ]);
    (id, opened)
}

/// Ruth's version, and her Field history since the add: (field, old, new, overwrote_newer).
async fn edits(pool: &PgPool) -> (i32, Vec<(String, Option<String>, Option<String>, bool)>) {
    let version = sqlx::query_scalar("select version from employee where first_name <> 'Hana'")
        .fetch_one(pool)
        .await
        .unwrap();
    let rows = sqlx::query_as(
        // the add wrote 8 rows: 5 Employee fields and 3 Pay rate ones
        "select field, old_value, new_value, overwrote_newer from field_change order by id offset 8",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    (version, rows)
}

#[sqlx::test(migrations = "../migrations")]
async fn a_section_save_writes_what_changed_with_its_history_and_bumps_the_version(pool: PgPool) {
    let user = hr(&pool).await;
    let (id, opened) = ruth_added(&pool, &user).await;
    let mut c = pool.acquire().await.unwrap();
    let typed = form(&[
        ("first_name", "Ruth"),
        ("last_name", " Alvarez-Diaz "),
        ("phone", "+1 415 555 0182"),
        ("date_of_birth", "1994-08-09"),
        ("personal_email", "ruth@fastmail.test"),
        ("address", "2140 Larkin Street"),
    ]);
    assert_eq!(
        save(&mut c, &user, &id, "personal", 1, &typed, &opened, false)
            .await
            .unwrap(),
        Ok(())
    );
    let (_, record) = profile(&mut c, &id).await.unwrap().unwrap();
    let stored: Vec<&str> = record.fields[5..]
        .iter()
        .map(|(_, raw, _)| raw.as_str())
        .collect();
    assert_eq!(
        stored,
        [
            "Ruth",
            "Alvarez-Diaz",
            "+1 415 555 0182",
            "1994-08-09",
            "ruth@fastmail.test",
            "2140 Larkin Street"
        ]
    );
    let (version, rows) = edits(&pool).await;
    assert_eq!(version, 2);
    let some = |v: &str| Some(v.to_owned());
    assert_eq!(
        rows,
        [
            (
                "last_name".to_owned(),
                some("Alvarez"),
                some("Alvarez-Diaz"),
                false
            ),
            ("phone".to_owned(), None, some("+1 415 555 0182"), false),
            ("date_of_birth".to_owned(), None, some("1994-08-09"), false),
            (
                "personal_email".to_owned(),
                None,
                some("ruth@fastmail.test"),
                false
            ),
            (
                "address".to_owned(),
                None,
                some("2140 Larkin Street"),
                false
            ),
        ]
    );
    // saving the same values again changes nothing, so writes nothing
    let reopened = form(&[
        ("first_name", "Ruth"),
        ("last_name", "Alvarez-Diaz"),
        ("phone", "+1 415 555 0182"),
        ("date_of_birth", "1994-08-09"),
        ("personal_email", "ruth@fastmail.test"),
        ("address", "2140 Larkin Street"),
    ]);
    assert_eq!(
        save(&mut c, &user, &id, "personal", 2, &typed, &reopened, false)
            .await
            .unwrap(),
        Ok(())
    );
    assert_eq!(edits(&pool).await.0, 2);
}

#[sqlx::test(migrations = "../migrations")]
async fn a_stale_save_warns_with_their_value_and_saving_anyway_marks_the_overwrite(pool: PgPool) {
    let user = hr(&pool).await;
    let (id, opened) = ruth_added(&pool, &user).await;
    let mut c = pool.acquire().await.unwrap();
    // someone else saves her phone and address while this form is open at version 1
    let theirs = form(&[
        ("phone", "0182"),
        ("address", "Apt 4"),
        ("first_name", "Ruth"),
        ("last_name", "Alvarez"),
    ]);
    save(&mut c, &user, &id, "personal", 1, &theirs, &opened, false)
        .await
        .unwrap()
        .unwrap();
    let mine = form(&[
        ("first_name", "Ruth"),
        ("last_name", "Alvarez"),
        ("phone", "0247"),
        ("address", ""),
    ]);
    assert_eq!(
        save(&mut c, &user, &id, "personal", 1, &mine, &opened, false)
            .await
            .unwrap(),
        Err("conflict Hana Rao\nphone 0182\naddress Apt 4".to_owned())
    );
    assert_eq!(edits(&pool).await.0, 2);
    assert_eq!(
        save(&mut c, &user, &id, "personal", 1, &mine, &opened, true)
            .await
            .unwrap(),
        Ok(())
    );
    let (version, rows) = edits(&pool).await;
    assert_eq!(version, 3);
    let last: Vec<_> = rows[2..]
        .iter()
        .map(|(f, .., o)| (f.as_str(), *o))
        .collect();
    assert_eq!(last, [("phone", true), ("address", true)]);
}

#[sqlx::test(migrations = "../migrations")]
async fn a_stale_save_of_fields_no_one_else_changed_just_saves(pool: PgPool) {
    let user = hr(&pool).await;
    let (id, opened) = ruth_added(&pool, &user).await;
    let mut c = pool.acquire().await.unwrap();
    // another section was saved since this form opened: version 2, but Personal is as it opened
    let job = form(&[
        ("job_title", "Coordinator"),
        ("employment_type", "full_time"),
        ("start_date", "2026-01-05"),
    ]);
    let job_opened = form(&[
        ("employment_type", "full_time"),
        ("start_date", "2026-01-05"),
    ]);
    save(&mut c, &user, &id, "job", 1, &job, &job_opened, false)
        .await
        .unwrap()
        .unwrap();
    let mine = form(&[
        ("first_name", "Ruth"),
        ("last_name", "Alvarez"),
        ("phone", "0247"),
    ]);
    assert_eq!(
        save(&mut c, &user, &id, "personal", 1, &mine, &opened, false)
            .await
            .unwrap(),
        Ok(())
    );
    let (version, rows) = edits(&pool).await;
    assert_eq!(version, 3);
    assert!(rows.iter().all(|(.., o)| !o));
}

#[sqlx::test(migrations = "../migrations")]
async fn a_section_save_refuses_every_problem_at_once_and_writes_nothing(pool: PgPool) {
    let user = hr(&pool).await;
    let (id, opened) = ruth_added(&pool, &user).await;
    let mut c = pool.acquire().await.unwrap();
    let personal = form(&[
        ("first_name", " "),
        ("last_name", "Alvarez"),
        ("date_of_birth", "9 Aug"),
        ("personal_email", "ruth@"),
    ]);
    assert_eq!(
        save(&mut c, &user, &id, "personal", 1, &personal, &opened, false)
            .await
            .unwrap(),
        Err("date_of_birth\nfirst_name\npersonal_email".to_owned())
    );
    // her own Manager; pay that would start before the job; a type S9 doesn't offer
    let job = form(&[
        ("manager_id", &id),
        ("employment_type", "intern"),
        ("start_date", "2026-02-01"),
    ]);
    let job_opened = form(&[
        ("employment_type", "full_time"),
        ("start_date", "2026-01-05"),
    ]);
    assert_eq!(
        save(&mut c, &user, &id, "job", 1, &job, &job_opened, false)
            .await
            .unwrap(),
        Err("manager_id\nemployment_type\nstart_date".to_owned())
    );
    assert_eq!(edits(&pool).await, (1, vec![]));
}

/// Who viewed what, per sensitive_view row.
async fn views(pool: &PgPool) -> Vec<(String, String)> {
    sqlx::query_as("select field, viewed_by_name from sensitive_view order by id")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_reveal_logs_the_viewer_and_returns_the_pay_in_force(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    // a raise still to come doesn't replace the rate in force
    sqlx::query(
        "insert into pay_rate (company_id, employee_id, amount, frequency, effective_date)
         select company_id, id, 4200, 'monthly', current_date + 400 from employee where id::text = $1",
    )
    .bind(&id)
    .execute(&pool)
    .await
    .unwrap();
    let shown = reveal_pay(&mut c, &user, &id).await.unwrap().unwrap();
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert!(shown[0].0.contains("4,200.00 a month") && shown[0].1.starts_with("Starts "));
    assert!(shown[1].0.contains("3,900.00 a month"), "{shown:?}");
    assert_eq!(shown[1].1, "In force, from 2026-01-05");
    assert_eq!(
        views(&pool).await,
        [("pay".to_owned(), "Hana Rao".to_owned())]
    );

    // with no log row written, nothing comes back
    let nobody = "00000000-0000-0000-0000-000000000000";
    assert!(reveal_pay(&mut c, nobody, &id).await.is_err());
    assert_eq!(views(&pool).await.len(), 1);
}

#[sqlx::test(migrations = "../migrations")]
async fn no_pay_on_record_reveals_nothing_and_logs_nothing(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(
        &mut c,
        &user,
        NewEmployee {
            pay: String::new(),
            ..ruth()
        },
    )
    .await
    .unwrap()
    .unwrap();
    assert!(pay(&mut c, &id).await.unwrap().is_empty());
    assert_eq!(reveal_pay(&mut c, &user, &id).await.unwrap(), None);
    assert!(views(&pool).await.is_empty());
}

#[sqlx::test(migrations = "../migrations")]
async fn a_rehire_reuses_the_archived_email_and_links_until_the_old_record_is_purged(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let old = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    // seeded archive: archiving arrives in M7
    sqlx::query(
        "update employee set end_date = '2025-06-30', start_date = '2024-01-02',
                delete_after = '2031-06-30' where id::text = $1",
    )
    .bind(&old)
    .execute(&pool)
    .await
    .unwrap();
    let new = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let link: Option<String> =
        sqlx::query_scalar("select previous_employee_id::text from employee where id::text = $1")
            .bind(&new)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(link.as_deref(), Some(old.as_str()));
    let logged: Vec<String> = sqlx::query_scalar(
        "select new_value from field_change
         where entity_id::text = $1 and field = 'previous_employee_id'",
    )
    .bind(&new)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(logged, [old.as_str()]);
    assert_eq!(
        previously(&mut c, &new).await.unwrap(),
        Some((old.clone(), "2025-06-30".to_owned()))
    );

    // a Purge (the scheduled job's path) clears the link
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("set local app.purge = 'on'")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("delete from employee where id::text = $1")
        .bind(&old)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(previously(&mut c, &new).await.unwrap(), None);
}

#[sqlx::test(migrations = "../migrations")]
async fn a_new_employee_has_no_previous_link(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    assert_eq!(previously(&mut c, &id).await.unwrap(), None);
}

/// The Company's today, `days` from now, as ISO (its date format in these tests).
async fn day(pool: &PgPool, days: i32) -> String {
    sqlx::query_scalar("select ((now() at time zone time_zone)::date + $1)::text from company")
        .bind(days)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn notes(rates: Vec<(String, String)>) -> Vec<String> {
    rates
        .into_iter()
        .map(|(_, n)| {
            n.split(',')
                .next()
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[sqlx::test(migrations = "../migrations")]
async fn the_rate_in_force_is_the_latest_started_by_today(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(
        &mut c,
        &user,
        NewEmployee {
            pay: String::new(),
            ..ruth()
        },
    )
    .await
    .unwrap()
    .unwrap();
    let (today, later) = (day(&pool, 0).await, day(&pool, 10).await);

    // only a rate still to come: none in force
    add_rate(&mut c, &user, &id, "4,000", "yearly", &later)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(notes(pay(&mut c, &id).await.unwrap()), ["Starts"]);
    // a rate starting today is in force
    add_rate(&mut c, &user, &id, "3,900.00", "monthly", &today)
        .await
        .unwrap()
        .unwrap();
    add_rate(&mut c, &user, &id, "20.5", "hourly", "2026-01-05")
        .await
        .unwrap()
        .unwrap();
    let rates = pay(&mut c, &id).await.unwrap();
    assert!(rates[0].0.contains("4,000.00 a year"), "{rates:?}");
    assert!(rates[2].0.contains("20.50 an hour"), "{rates:?}");
    assert_eq!(notes(rates), ["Starts", "In", "Earlier"]);

    // each rate wrote its amount, frequency and date to Field history
    let logged: Vec<(String, Option<String>)> = sqlx::query_as(
        "select field, new_value from field_change where entity = 'pay_rate' order by id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(logged.len(), 9);
    assert_eq!(
        logged[0],
        ("amount".to_owned(), None),
        "the amount is never written to history"
    );
    assert_eq!(
        logged[1],
        ("frequency".to_owned(), Some("yearly".to_owned()))
    );
    assert_eq!(logged[2], ("effective_date".to_owned(), Some(later)));
}

#[sqlx::test(migrations = "../migrations")]
async fn a_rate_with_problems_or_a_taken_date_writes_nothing(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let written = async || -> i64 {
        sqlx::query_scalar("select count(*) from pay_rate")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    // before their start date, not a number, not a frequency
    let refused = add_rate(&mut c, &user, &id, "lots", "daily", "2026-01-04")
        .await
        .unwrap();
    assert_eq!(refused, Err("amount\nfrequency\neffective_date".to_owned()));
    // a rate already starts on their start date
    let refused = add_rate(&mut c, &user, &id, "4,000", "monthly", "2026-01-05")
        .await
        .unwrap();
    assert_eq!(refused, Err("taken".to_owned()));
    assert_eq!(written().await, 1);
    let history: i64 =
        sqlx::query_scalar("select count(*) from field_change where entity = 'pay_rate'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(history, 3);
}

#[sqlx::test(migrations = "../migrations")]
async fn bank_and_id_saves_what_was_typed_keeps_blanks_and_masks_all_but_a_long_tail(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let masked =
        |v: Vec<(String, Option<String>)>| v.into_iter().map(|(_, m)| m).collect::<Vec<_>>();
    assert_eq!(
        masked(sensitive(&mut c, &id).await.unwrap()),
        [None, None, None, None, None, None]
    );

    let typed = form(&[
        ("bank_name", " Harbour Bank "),
        ("bank_account_number", "12344412"),
        ("bank_routing_code", "20-00-00"),
        ("tax_id", "7730"),
    ]);
    save_sensitive(&mut c, &user, &id, &typed)
        .await
        .unwrap()
        .unwrap();
    let dots = Some("••••".to_owned());
    assert_eq!(
        masked(sensitive(&mut c, &id).await.unwrap()),
        [
            None,
            dots.clone(),
            Some("•••• 4412".to_owned()),
            dots.clone(),
            None,
            dots.clone()
        ]
    );
    let (v1, rows) = edits(&pool).await;
    assert_eq!(rows.len(), 4, "{rows:?}");
    assert!(rows.contains(&("bank_name".to_owned(), None, None, false)));

    // a blank keeps the stored value; only what changed is written
    let typed = form(&[("bank_account_number", ""), ("tax_id", "123-45-6789")]);
    save_sensitive(&mut c, &user, &id, &typed)
        .await
        .unwrap()
        .unwrap();
    let (v2, rows) = edits(&pool).await;
    assert_eq!(v2, v1 + 1);
    assert_eq!(rows[4..], [("tax_id".to_owned(), None, None, false)]);
    assert_eq!(
        sensitive(&mut c, &id).await.unwrap()[5].1.as_deref(),
        Some("•••• 6789")
    );
    // and a save that changes nothing writes nothing
    save_sensitive(&mut c, &user, &id, &typed)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(edits(&pool).await.0, v2);
}

#[sqlx::test(migrations = "../migrations")]
async fn a_bank_and_id_reveal_returns_one_field_and_logs_it(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let typed = form(&[("bank_account_number", "12344412")]);
    save_sensitive(&mut c, &user, &id, &typed)
        .await
        .unwrap()
        .unwrap();

    let shown = reveal_sensitive(&mut c, &user, &id, "bank_account_number")
        .await
        .unwrap();
    assert_eq!(shown.as_deref(), Some("12344412"));
    assert_eq!(
        views(&pool).await,
        [("bank_account_number".to_owned(), "Hana Rao".to_owned())]
    );
    // unset, or not a Bank and ID field: nothing back, nothing logged
    assert_eq!(
        reveal_sensitive(&mut c, &user, &id, "tax_id")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        reveal_sensitive(&mut c, &user, &id, "company_id")
            .await
            .unwrap(),
        None
    );
    // with no log row written, nothing comes back
    let nobody = "00000000-0000-0000-0000-000000000000";
    assert!(
        reveal_sensitive(&mut c, nobody, &id, "bank_account_number")
            .await
            .is_err()
    );
    assert_eq!(views(&pool).await.len(), 1);
}

#[sqlx::test(migrations = "../migrations")]
async fn emergency_contacts_add_edit_move_and_remove_each_with_their_history(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let names = |l: Vec<(String, String, String, String)>| {
        l.into_iter().map(|(_, n, ..)| n).collect::<Vec<_>>()
    };
    for (name, rel) in [
        ("Lucía Ortega", " Sister "),
        ("Ben Alvarez", ""),
        ("Ana Ruiz", "Friend"),
    ] {
        save_contact(&mut c, &user, &id, "", [name, rel, "+1 650 555 0119"])
            .await
            .unwrap()
            .unwrap();
    }
    let list = contacts(&mut c, &id).await.unwrap();
    assert_eq!(
        names(list.clone()),
        ["Lucía Ortega", "Ben Alvarez", "Ana Ruiz"]
    );
    assert_eq!(list[0].2, "Sister");
    // the same new contact sent twice (a double click) is added once
    save_contact(
        &mut c,
        &user,
        &id,
        "",
        ["Ana Ruiz", "Friend", "+1 650 555 0119"],
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(contacts(&mut c, &id).await.unwrap().len(), 3);
    let (v1, rows) = edits(&pool).await;
    // 3 fields, then 2 with no relationship, then 3
    assert_eq!(rows.len(), 8, "{rows:?}");
    assert_eq!(
        rows[0],
        (
            "name".to_owned(),
            None,
            Some("Lucía Ortega".to_owned()),
            false
        )
    );

    // an edit writes only what changed
    let ben = &list[1].0;
    save_contact(
        &mut c,
        &user,
        &id,
        ben,
        ["Ben Alvarez", "", "+1 650 555 0120"],
    )
    .await
    .unwrap()
    .unwrap();
    let (v2, rows) = edits(&pool).await;
    assert_eq!(v2, v1 + 1);
    assert_eq!(
        rows[8..],
        [(
            "phone".to_owned(),
            Some("+1 650 555 0119".to_owned()),
            Some("+1 650 555 0120".to_owned()),
            false
        )]
    );

    // moving up swaps two places; the same Move sent twice moves once
    for _ in 0..2 {
        change_contact(&mut c, &user, &id, &list[2].0, "up", Some(2))
            .await
            .unwrap()
            .unwrap();
    }
    assert_eq!(
        names(contacts(&mut c, &id).await.unwrap()),
        ["Lucía Ortega", "Ana Ruiz", "Ben Alvarez"]
    );
    let (v3, rows) = edits(&pool).await;
    assert_eq!(v3, v2 + 1);
    assert_eq!(
        rows[9..],
        [
            (
                "sort_order".to_owned(),
                Some("2".to_owned()),
                Some("1".to_owned()),
                false
            ),
            (
                "sort_order".to_owned(),
                Some("1".to_owned()),
                Some("2".to_owned()),
                false
            ),
        ]
    );
    // the first can't move up
    change_contact(&mut c, &user, &id, &list[0].0, "up", Some(0))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(edits(&pool).await.0, v3);

    // removing keeps the old values in history
    change_contact(&mut c, &user, &id, &list[0].0, "remove", None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        names(contacts(&mut c, &id).await.unwrap()),
        ["Ana Ruiz", "Ben Alvarez"]
    );
    let (_, rows) = edits(&pool).await;
    assert_eq!(rows.len(), 14);
    assert!(rows.contains(&(
        "relationship".to_owned(),
        Some("Sister".to_owned()),
        None,
        false
    )));
}

#[sqlx::test(migrations = "../migrations")]
async fn an_emergency_contact_without_a_name_or_phone_or_already_removed_is_refused(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let v0 = edits(&pool).await;
    assert!(
        save_contact(&mut c, &user, &id, "", [" ", "", "+1 650"])
            .await
            .unwrap()
            .is_err()
    );
    assert!(
        save_contact(&mut c, &user, &id, "", ["Ben", "", ""])
            .await
            .unwrap()
            .is_err()
    );
    let gone = "00000000-0000-0000-0000-000000000000";
    assert!(
        save_contact(&mut c, &user, &id, gone, ["Ben", "", "+1 650"])
            .await
            .unwrap()
            .is_err()
    );
    assert!(
        change_contact(&mut c, &user, &id, gone, "remove", None)
            .await
            .unwrap()
            .is_err()
    );
    assert_eq!(edits(&pool).await, v0);
    assert!(contacts(&mut c, &id).await.unwrap().is_empty());
}

/// Document kinds Passport (sensitive) and Contract (not); returns their ids in that order.
async fn kinds(pool: &PgPool) -> (String, String) {
    sqlx::query_as(
        "with k as (insert into document_kind (company_id, name, sensitive)
                    select id, n, s from company, (values ('Passport', true), ('Contract', false)) v (n, s)
                    returning id, sensitive)
         select (select id::text from k where sensitive), (select id::text from k where not sensitive)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// An Employee-role login for another current Employee, Ben, with no reports.
async fn ben(pool: &PgPool) -> String {
    sqlx::query_scalar(
        "with e as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                    select id, 'Ben', 'Okafor', 'ben@acme.test', '2025-01-01' from company
                    returning id, company_id)
         insert into app_user (company_id, employee_id, email, role)
         select company_id, id, 'ben@acme.test', 'employee' from e returning id::text",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn an_upload_records_the_document_with_its_history_and_refuses_with_nothing_written(
    pool: PgPool,
) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let (passport, contract) = kinds(&pool).await;
    let up = async |c: &mut sqlx::PgConnection, who: &str, kind: &str, expires: &str, key: &str| {
        documents::add(
            c,
            who,
            &id,
            kind,
            expires,
            "passport.pdf",
            "application/pdf",
            9,
            key,
        )
        .await
        .unwrap()
    };
    let ben = ben(&pool).await;
    let before = rows(&pool).await;
    assert_eq!(
        up(&mut c, &user, &passport, "15 Jan", "k0").await,
        Err("date")
    );
    assert_eq!(up(&mut c, &user, "nope", "", "k0").await, Err("kind"));
    assert_eq!(up(&mut c, &ben, &contract, "", "k0").await, Err("denied"));
    assert_eq!(rows(&pool).await, before);

    assert_eq!(
        up(&mut c, &user, &passport, " 2027-01-15 ", "k1").await,
        Ok(())
    );
    let docs = documents::list(&mut c, &user, &id).await.unwrap().unwrap();
    assert_eq!(docs.len(), 1);
    assert_eq!(
        (
            docs[0].kind.as_str(),
            docs[0].expires.as_deref(),
            docs[0].sensitive
        ),
        ("Passport", Some("2027-01-15"), true)
    );
    assert!(docs[0].uploaded.starts_with("Uploaded by Hana Rao, "));
    let history: Vec<(String, String)> = sqlx::query_as(
        "select field, new_value from field_change where entity = 'document' order by id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        history,
        [
            ("kind".to_owned(), "Passport".to_owned()),
            ("filename".to_owned(), "passport.pdf".to_owned()),
            ("expires_on".to_owned(), "2027-01-15".to_owned()),
        ]
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn a_sensitive_download_is_logged_first_and_others_see_nothing(pool: PgPool) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let (passport, contract) = kinds(&pool).await;
    for (kind, key) in [(&passport, "k1"), (&contract, "k2")] {
        documents::add(
            &mut c,
            &user,
            &id,
            kind,
            "",
            "scan.pdf",
            "application/pdf",
            9,
            key,
        )
        .await
        .unwrap()
        .unwrap();
    }
    let docs = documents::list(&mut c, &user, &id).await.unwrap().unwrap();
    let doc = |sensitive: bool| {
        docs.iter()
            .find(|d| d.sensitive == sensitive)
            .unwrap()
            .id
            .clone()
    };
    let (secret, plain) = (doc(true), doc(false));

    let got = documents::download(&mut c, &user, &plain).await.unwrap();
    assert_eq!(got.map(|(.., key)| key).as_deref(), Some("k2"));
    assert!(
        views(&pool).await.is_empty(),
        "a plain download isn't a reveal"
    );
    let got = documents::download(&mut c, &user, &secret).await.unwrap();
    assert_eq!(got.map(|(.., key)| key).as_deref(), Some("k1"));
    assert_eq!(
        views(&pool).await,
        [(format!("document:{secret}"), "Hana Rao".to_owned())]
    );

    // another Employee sees neither the list nor a file, and nothing is logged
    let ben = ben(&pool).await;
    assert!(documents::list(&mut c, &ben, &id).await.unwrap().is_none());
    assert!(
        documents::download(&mut c, &ben, &secret)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        documents::download(&mut c, &ben, &plain)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        documents::download(&mut c, &user, "00000000-0000-0000-0000-000000000000")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(views(&pool).await.len(), 1);

    // Ben as Ruth's manager: still neither the list nor a file (Managers never see Documents)
    sqlx::query(
        "update employee set manager_id = (select employee_id from app_user where id::text = $1)
         where id::text = $2",
    )
    .bind(&ben)
    .bind(&id)
    .execute(&pool)
    .await
    .unwrap();
    assert!(documents::list(&mut c, &ben, &id).await.unwrap().is_none());
    assert!(
        documents::download(&mut c, &ben, &secret)
            .await
            .unwrap()
            .is_none()
    );

    // Ruth herself sees both, and her own sensitive download is a logged reveal
    let ruth: String = sqlx::query_scalar(
        "insert into app_user (company_id, employee_id, email, role)
         select company_id, id, work_email, 'employee' from employee where id::text = $1
         returning id::text",
    )
    .bind(&id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let own = documents::list(&mut c, &ruth, &id).await.unwrap().unwrap();
    assert_eq!(own.len(), 2);
    assert!(
        documents::download(&mut c, &ruth, &secret)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(views(&pool).await.len(), 2);
    assert_eq!(views(&pool).await[1].1, "Ruth Alvarez");
}

#[sqlx::test(migrations = "../migrations")]
async fn history_hides_what_the_viewer_may_not_see_and_never_returns_pay_or_bank_values(
    pool: PgPool,
) {
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let typed = form(&[("bank_account_number", "12344412"), ("tax_id", "7730")]);
    save_sensitive(&mut c, &user, &id, &typed)
        .await
        .unwrap()
        .unwrap();
    let (passport, contract) = kinds(&pool).await;
    for (kind, name, key) in [
        (&passport, "passport.pdf", "k1"),
        (&contract, "deal.pdf", "k2"),
    ] {
        documents::add(
            &mut c,
            &user,
            &id,
            kind,
            "",
            name,
            "application/pdf",
            9,
            key,
        )
        .await
        .unwrap()
        .unwrap();
    }
    let sections = |h: &app::History| -> Vec<String> {
        let mut v: Vec<String> = h.events.iter().map(|e| e.section.clone()).collect();
        v.sort();
        v.dedup();
        v
    };

    // the writer itself keeps them out of `field_change` (TRD §4), whoever reads it later
    let stored: i64 = sqlx::query_scalar(
        "select count(*) from field_change
         where (entity = 'employee_sensitive' or (entity = 'pay_rate' and field = 'amount'))
           and (old_value is not null or new_value is not null)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, 0);

    let full = history_of(&mut c, &id, true, true, true).await.unwrap();
    assert_eq!(full.created.len(), 10, "created date in the Company format");
    assert_eq!(
        sections(&full),
        ["Bank and ID", "Documents", "Job", "Pay", "Personal"]
    );
    assert_eq!(full.events[0].section, "Documents", "newest first");
    let shown = format!("{full:?}");
    for secret in ["3,900", "3900", "12344412", "7730"] {
        assert!(!shown.contains(secret), "{secret} reached the history");
    }
    let amount = full
        .events
        .iter()
        .find(|e| e.field == "Pay amount")
        .unwrap();
    assert!(amount.masked && amount.old.is_none() && amount.new.is_none());
    let start = full
        .events
        .iter()
        .find(|e| e.field == "Start date")
        .unwrap();
    assert_eq!(start.new.as_deref(), Some("2026-01-05"));
    assert_eq!(start.by, "Hana Rao");

    // no sensitive right: no Pay or Bank and ID rows, and no Document of a sensitive kind
    let plain = history_of(&mut c, &id, false, true, false).await.unwrap();
    let docs: Vec<_> = plain
        .events
        .iter()
        .filter(|e| e.section == "Documents")
        .collect();
    assert!(
        plain
            .events
            .iter()
            .all(|e| ["Documents", "Job", "Personal"].contains(&e.section.as_str()))
    );
    assert!(docs.iter().any(|e| e.new.as_deref() == Some("deal.pdf")));
    assert!(!format!("{plain:?}").contains("passport"));
    // no Documents right
    let none = history_of(&mut c, &id, false, false, false).await.unwrap();
    assert!(
        none.events
            .iter()
            .all(|e| e.section == "Job" || e.section == "Personal")
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn the_access_log_names_each_reveal_newest_first_filters_and_is_hr_only(pool: PgPool) {
    use app::settings::{access_csv, access_log};
    let user = hr(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let id = add(&mut c, &user, ruth()).await.unwrap().unwrap();
    let typed = form(&[("tax_id", "987-65-7730")]);
    save_sensitive(&mut c, &user, &id, &typed)
        .await
        .unwrap()
        .unwrap();
    let (passport, _) = kinds(&pool).await;
    documents::add(
        &mut c,
        &user,
        &id,
        &passport,
        "",
        "passport.pdf",
        "application/pdf",
        9,
        "k1",
    )
    .await
    .unwrap()
    .unwrap();
    let empty = access_log(&mut c, &user, "", "", 200)
        .await
        .unwrap()
        .unwrap();
    assert!(empty.rows.is_empty() && empty.people.is_empty() && empty.viewers.is_empty());

    reveal_pay(&mut c, &user, &id).await.unwrap().unwrap();
    reveal_sensitive(&mut c, &user, &id, "tax_id")
        .await
        .unwrap()
        .unwrap();
    let doc = documents::list(&mut c, &user, &id).await.unwrap().unwrap()[0]
        .id
        .clone();
    documents::download(&mut c, &user, &doc)
        .await
        .unwrap()
        .unwrap();

    let log = access_log(&mut c, &user, "", "", 200)
        .await
        .unwrap()
        .unwrap();
    let what: Vec<(&str, &str, &str)> = log
        .rows
        .iter()
        .map(|(_, who, what, by)| (who.as_str(), what.as_str(), by.as_str()))
        .collect();
    assert_eq!(
        what,
        [
            (
                "Ruth Alvarez",
                "Passport document (passport.pdf)",
                "Hana Rao"
            ),
            ("Ruth Alvarez", "Tax ID", "Hana Rao"),
            ("Ruth Alvarez", "Pay", "Hana Rao"),
        ]
    );
    assert_eq!(log.people, [(id.clone(), "Ruth Alvarez".to_owned())]);
    assert_eq!(log.viewers, [(user.clone(), "Hana Rao".to_owned())]);
    assert!(
        !format!("{log:?}").contains("7730"),
        "names the field, never the value"
    );

    let other = "00000000-0000-0000-0000-000000000000";
    let rows = async |c: &mut sqlx::PgConnection, p: &str, v: &str, n: i64| {
        access_log(c, &user, p, v, n)
            .await
            .unwrap()
            .unwrap()
            .rows
            .len()
    };
    assert_eq!(rows(&mut c, &id, &user, 200).await, 3);
    assert_eq!(rows(&mut c, other, "", 200).await, 0);
    assert_eq!(rows(&mut c, "", other, 200).await, 0);
    assert_eq!(rows(&mut c, "", "", 2).await, 2);
    assert_eq!(access_csv(&log.rows).lines().count(), 4);

    // an export is itself a row with no person: listed, but never under a person's filter
    use app::settings::export_access_log;
    let ben = ben(&pool).await;
    assert!(
        export_access_log(&mut c, &ben, "", "")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        rows(&mut c, "", "", 200).await,
        3,
        "a refused export logs nothing"
    );
    let exported = export_access_log(&mut c, &user, "", "")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(exported.rows.len(), 3);
    let log = access_log(&mut c, &user, "", "", 200)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            log.rows[0].1.as_str(),
            log.rows[0].2.as_str(),
            log.rows[0].3.as_str()
        ),
        ("", "Access log export", "Hana Rao")
    );
    assert_eq!(log.people.len(), 1);
    assert_eq!(rows(&mut c, &id, "", 200).await, 3);

    assert!(
        access_log(&mut c, &ben, "", "", 200)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn each_section_is_stamped_with_its_newest_change_and_who_made_or_approved_it(pool: PgPool) {
    let user = hr(&pool).await;
    // as the server does, in one transaction, so the add's own rows are not updates
    let mut tx = pool.begin().await.unwrap();
    let id = add(&mut tx, &user, ruth()).await.unwrap().unwrap();
    tx.commit().await.unwrap();
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(stamps(&mut c, &id).await.unwrap(), []);
    sqlx::query("update company set date_format = 'D MMM YYYY'")
        .execute(&pool)
        .await
        .unwrap();
    // field_change is append-only, so the dated changes go to Zed, added on 1 Jan 2025
    let zed: String = sqlx::query_scalar(
        "insert into employee (company_id, first_name, last_name, work_email, start_date, created_at)
         select company_id, 'Zed', 'Lee', 'zed@acme.test', '2025-01-01', '2025-01-01' from app_user
         returning id::text",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into field_change (company_id, employee_id, entity, field, source, changed_at,
                                   changed_by_name, approved_by_name)
         select company_id, id, v.entity, v.field, 'manual', v.at::timestamptz, v.by, v.approved
         from employee, (values
             ('employee', 'job_title', '2025-02-01 12:00', 'Cy Lee', null),
             ('employee', 'job_title', '2025-03-14 12:00', 'Hana Rao', null),
             ('employee', 'phone', '2025-05-02 12:00', 'Ruth Alvarez', 'Hana Rao'),
             ('pay_rate', 'amount', '2025-04-01 12:00', null, null),
             ('employee', 'work_email', '2025-06-01 12:00', 'Hana Rao', null)
         ) v (entity, field, at, by, approved)
         where first_name = 'Zed'",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into field_change (company_id, employee_id, entity, field, source, changed_by_name)
         select company_id, id, 'employee_sensitive', 'tax_id', 'manual', 'Hana Rao'
         from employee where first_name = 'Zed'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (today, format): (String, String) = sqlx::query_as(
        "select (now() at time zone time_zone)::date::text, date_format from company",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    // a change this year drops the year; work email is in no section
    assert_eq!(
        stamps(&mut c, &zed).await.unwrap(),
        [
            (
                "bank".to_owned(),
                format!(
                    "Updated {} by Hana Rao",
                    app::format::day_month(&today, &format)
                )
            ),
            (
                "job".to_owned(),
                "Updated 14 Mar 2025 by Hana Rao".to_owned()
            ),
            ("pay".to_owned(), "Updated 1 Apr 2025".to_owned()),
            (
                "personal".to_owned(),
                "Updated 2 May 2025 by Hana Rao".to_owned()
            ),
        ]
    );
}
