// CSV import (S5, #95): nothing is written before Import, then the valid rows go in as one
// transaction with Field history of source `import`, and error rows keep their messages.
use app::import::{create, run, save_matching, view};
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
    // a second press finds it done
    assert_eq!(run(&mut tx, &user, &job).await.unwrap(), Err("gone"));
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
