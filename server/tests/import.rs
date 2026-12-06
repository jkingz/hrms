#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// CSV import (S5, #95): nothing is written before Import, then the valid rows go in as one
// transaction with Field history of source `import`, and error rows keep their messages.
use app::import::{create, fix, run, save_matching, to_fix, to_fix_count, view};
use sqlx::PgPool;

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

const FILE: &str = "First name,Last name,Email,Start date,Type,Reports to,Pay\n\
Ruth,Alvarez,ruth@acme.test,2026-01-05,Full-time,hana@acme.test,\"3,900.00\"\n\
Sam,Lee,sam@acme.test,2026-02-01,Contractor,ruth@acme.test,\n\
Bad,Row,not-an-email,2026-01-01,Full-time,,\n";

#[sqlx::test(migrations = "../migrations")]
async fn nothing_is_written_until_import_then_valid_rows_go_in_with_import_history(pool: PgPool) {
    let user = hr(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    let job = create(&mut tx, &user, "people.csv", FILE.as_bytes())
        .await
        .unwrap()
        .unwrap();
    // matched by name, so the choices are the guesses
    let v = view(&mut tx, &user, &job).await.unwrap().unwrap();
    let choices: Vec<String> = v.columns.iter().map(|c| c.2.clone()).collect();
    assert_eq!((v.total, v.ready, v.problems.len()), (3, 2, 1));
    assert_eq!(
        save_matching(&mut tx, &user, &job, &choices).await.unwrap(),
        Ok(())
    );
    let employees: i64 = sqlx::query_scalar("select count(*) from employee")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(employees, 1);

    assert_eq!(run(&mut tx, &user, &job).await.unwrap(), Ok(2));
    let (n, bad, history): (i64, i64, i64) = sqlx::query_as(
        "select (select count(*) from employee), (select count(*) from import_row where errors <> '[]'),
                (select count(*) from field_change where source = 'import')",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!((n, bad), (3, 1));
    assert!(history > 6, "{history}");
    let manager: String = sqlx::query_scalar(
        "select m.first_name from employee e join employee m on m.id = e.manager_id where e.first_name = 'Sam'",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(manager, "Ruth");
    // a second press finds it done, and adds no one
    assert_eq!(run(&mut tx, &user, &job).await.unwrap(), Err("done"));
}

#[sqlx::test(migrations = "../migrations")]
async fn an_employee_without_the_permission_cannot_import(pool: PgPool) {
    let user = hr(&pool).await;
    sqlx::query("update app_user set role = 'employee'")
        .execute(&pool)
        .await
        .unwrap();
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(
        create(&mut c, &user, "a.csv", FILE.as_bytes())
            .await
            .unwrap(),
        Err("denied")
    );
}

/// Uploads `FILE` and imports it, leaving the bad row (row 4) for the inbox.
async fn imported(c: &mut sqlx::PgConnection, user: &str) -> String {
    let job = create(c, user, "people.csv", FILE.as_bytes())
        .await
        .unwrap()
        .unwrap();
    let v = view(c, user, &job).await.unwrap().unwrap();
    let choices: Vec<String> = v.columns.iter().map(|c| c.2.clone()).collect();
    save_matching(c, user, &job, &choices)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(run(c, user, &job).await.unwrap(), Ok(2));
    job
}

fn values(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect()
}

// #98: a row that didn't import waits in the inbox; fixing it there adds the Employee
#[sqlx::test(migrations = "../migrations")]
async fn a_row_fixed_in_the_inbox_becomes_an_employee_and_leaves_it(pool: PgPool) {
    let user = hr(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    let job = imported(&mut tx, &user).await;

    let rows = to_fix(&mut tx, &user).await.unwrap().unwrap();
    assert_eq!(rows.len(), 1);
    let (r, email) = (&rows[0], |r: &app::inbox::RowToFix| {
        r.fields
            .iter()
            .find(|f| f.0 == "work_email")
            .cloned()
            .unwrap()
    });
    assert_eq!(
        (r.job.as_str(), r.row, r.who.as_str()),
        (job.as_str(), 4, "Bad Row")
    );
    assert_eq!(
        (email(r).2, email(r).3),
        ("not-an-email".into(), "Not an email address".into())
    );

    // still wrong: the typing is kept with the new problem, and nothing is added
    let still = fix(
        &mut tx,
        &user,
        &job,
        4,
        &values(&[("work_email", "still wrong"), ("pay", "1,000.00")]),
    )
    .await
    .unwrap();
    assert_eq!(still, Ok(None));
    let rows = to_fix(&mut tx, &user).await.unwrap().unwrap();
    assert_eq!(
        (email(&rows[0]).2, email(&rows[0]).3),
        ("still wrong".into(), "Not an email address".into())
    );
    // a valid pay is never sent back (TRD §4: Reveal, logged)
    let pay = rows[0].fields.iter().find(|f| f.0 == "pay").unwrap();
    assert_eq!((pay.2.as_str(), pay.3.as_str()), ("", ""));

    // a key that isn't a matched column is ignored
    let fixed = fix(
        &mut tx,
        &user,
        &job,
        4,
        &values(&[
            ("work_email", "bo@acme.test"),
            ("first_name", "Bo"),
            ("manager", "ruth@acme.test"),
            ("job_title", "CEO"),
            ("pay", ""),
        ]),
    )
    .await
    .unwrap()
    .unwrap()
    .expect("added");
    assert!(to_fix(&mut tx, &user).await.unwrap().unwrap().is_empty());
    let (name, title, manager, history): (String, Option<String>, String, i64) = sqlx::query_as(
        "select e.first_name, e.job_title, m.first_name,
                (select count(*) from field_change f where f.employee_id = e.id and f.source = 'import')
         from employee e join employee m on m.id = e.manager_id where e.id::text = $1",
    )
    .bind(&fixed)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        (name.as_str(), title, manager.as_str()),
        ("Bo", None, "Ruth")
    );
    assert!(history > 3, "{history}");
    // the blank pay input kept the amount saved with the earlier attempt
    let amount: String =
        sqlx::query_scalar("select amount::text from pay_rate where employee_id::text = $1")
            .bind(&fixed)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(amount, "1000.00");
    // a second submit finds it fixed
    assert_eq!(
        fix(&mut tx, &user, &job, 4, &values(&[])).await.unwrap(),
        Err("gone")
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn the_inbox_has_no_rows_from_unfinished_imports_and_only_hr_sees_them(pool: PgPool) {
    let user = hr(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    let draft = create(&mut tx, &user, "people.csv", FILE.as_bytes())
        .await
        .unwrap()
        .unwrap();
    assert!(to_fix(&mut tx, &user).await.unwrap().unwrap().is_empty());
    assert_eq!(to_fix_count(&mut tx, &user).await.unwrap(), Some(0));
    assert_eq!(
        fix(&mut tx, &user, &draft, 4, &values(&[])).await.unwrap(),
        Err("gone")
    );
    let job = imported(&mut tx, &user).await;
    assert_eq!(to_fix_count(&mut tx, &user).await.unwrap(), Some(1));

    sqlx::query("update app_user set role = 'employee'")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(to_fix(&mut tx, &user).await.unwrap().is_none());
    assert_eq!(to_fix_count(&mut tx, &user).await.unwrap(), None);
    assert_eq!(
        fix(
            &mut tx,
            &user,
            &job,
            4,
            &values(&[("work_email", "bo@acme.test")])
        )
        .await
        .unwrap(),
        Err("denied")
    );
}
