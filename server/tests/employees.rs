// Adding an Employee (S11, #67): what one save writes, and what it refuses with nothing written.
use app::employees::{FULL, NewEmployee, add, directory};
use sqlx::PgPool;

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
    let history: Vec<(String, String, String)> = sqlx::query_as(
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
    let rows: Vec<(String, Option<String>, String)> = directory(&mut c)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, name, .., manager, status)| (name, manager, status))
        .collect();
    let hana = || Some("Hana Rao".to_owned());
    assert_eq!(
        rows,
        [
            ("Abe Lee".to_owned(), hana(), "upcoming".to_owned()),
            ("Bo Lee".to_owned(), hana(), "leaving".to_owned()),
            ("Cy Lee".to_owned(), hana(), "archived".to_owned()),
            ("Hana Rao".to_owned(), None, "employed".to_owned()),
        ]
    );
}
