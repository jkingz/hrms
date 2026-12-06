#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// An Ask (#114): HR asks an Employee for a missing detail or a Document; sending it clears it.
use app::ask::store::{ask, open};
use app::tray::{mine, propose, send};
use sqlx::PgPool;

/// A Company with HR (Hana) and an Employee, Ruth: (Hana's User, Ruth's User, Ruth's Employee id).
async fn company(pool: &PgPool) -> (String, String, String) {
    sqlx::query_as(
        "with c as (insert into company (name) values ('Acme') returning id),
              e as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                    select id, n, 'X', n || '@acme.test', '2026-01-05' from c, unnest('{Hana,Ruth}'::text[]) n
                    returning id, company_id, first_name),
              u as (insert into app_user (company_id, employee_id, email, role)
                    select company_id, id, first_name || '@acme.test',
                           case when first_name = 'Hana' then 'hr_admin' else 'employee' end::user_role from e
                    returning id, employee_id)
         select (select u.id::text from u join e on e.id = u.employee_id where first_name = 'Hana'),
                (select u.id::text from u join e on e.id = u.employee_id where first_name = 'Ruth'),
                (select id::text from e where first_name = 'Ruth')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn only_hr_asks_once_with_history_and_a_notification_and_sending_it_clears_it(pool: PgPool) {
    let (hana, ruth, id) = company(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    // only HR asks, and only for something that can be asked for
    assert!(
        ask(&mut c, &ruth, &id, "bank_account_number", "")
            .await
            .unwrap()
            .is_err()
    );
    assert!(ask(&mut c, &hana, &id, "pay", "").await.unwrap().is_err());
    assert_eq!(count(&pool, "select count(*) from ask").await, 0);

    ask(&mut c, &hana, &id, "bank_account_number", "For payroll")
        .await
        .unwrap()
        .unwrap();
    // asking again while it's open changes nothing
    ask(&mut c, &hana, &id, "bank_account_number", "")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        count(&pool, "select count(*) from ask where done_at is null").await,
        1
    );
    assert_eq!(
        count(
            &pool,
            "select count(*) from field_change where entity = 'ask'"
        )
        .await,
        1
    );
    let body: String = sqlx::query_scalar("select body from notification where user_id::text = $1")
        .bind(&ruth)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(body, "Hana in HR asked for your bank account.");

    // Ruth's task links straight to the field
    let asked = mine(&mut c, &id).await.unwrap().asked;
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (
            &asked[0].0[..],
            &asked[0].1[..],
            &asked[0].2[..],
            &asked[0].4[..],
            asked[0].5.as_deref()
        ),
        (
            "Add your bank account",
            "/me/edit/bank_account_number",
            "Add bank account",
            "Hana X",
            Some("For payroll")
        )
    );

    // a draft alone doesn't answer it; sending does, with its history row
    propose(&mut c, &ruth, &id, "bank_account_number", "12345678")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(open(&mut c, &id, "YYYY-MM-DD").await.unwrap().len(), 1);
    send(&mut c, &ruth, &id).await.unwrap().unwrap();
    assert!(mine(&mut c, &id).await.unwrap().asked.is_empty());
    assert_eq!(
        count(
            &pool,
            "select count(*) from field_change where entity = 'ask' and changed_by_name = 'Ruth X'"
        )
        .await,
        1
    );
    // and HR may ask again once it's done
    ask(&mut c, &hana, &id, "bank_account_number", "")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(count(&pool, "select count(*) from ask").await, 2);
}

#[sqlx::test(migrations = "../migrations")]
async fn an_upload_of_the_kind_asked_for_clears_it(pool: PgPool) {
    let (hana, ruth, id) = company(&pool).await;
    let kind: String = sqlx::query_scalar(
        "insert into document_kind (company_id, name) select company_id, 'Work permit' from employee
         where first_name = 'Ruth' returning id::text",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();
    ask(&mut c, &hana, &id, &format!("document:{kind}"), "")
        .await
        .unwrap()
        .unwrap();
    let asked = mine(&mut c, &id).await.unwrap().asked;
    assert_eq!(
        (&asked[0].0[..], asked[0].1.clone()),
        (
            "Upload your work permit",
            format!("/me/documents?kind={kind}")
        )
    );
    app::documents::propose(
        &mut c,
        &ruth,
        &kind,
        "",
        "permit.pdf",
        "application/pdf",
        10,
        "k1",
    )
    .await
    .unwrap()
    .unwrap();
    assert!(mine(&mut c, &id).await.unwrap().asked.is_empty());
}
