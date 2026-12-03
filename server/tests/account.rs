// E6 Account (#115): the export holds only the signed-in User's own data, in full, and reading
// bank and pay is logged.
use app::account::export;
use sqlx::PgPool;

#[sqlx::test(migrations = "../migrations")]
async fn export_is_own_data_only_and_logs_the_sensitive_read(pool: PgPool) {
    let (ruth, hana): (String, String) = sqlx::query_as(
        "with c as (insert into company (name) values ('Acme') returning id),
              e as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                    select id, n, 'X', n || '@acme.test', '2026-01-05' from c, unnest('{Hana,Ruth}'::text[]) n
                    returning id, company_id, first_name),
              s as (insert into employee_sensitive (company_id, employee_id, bank_account_number)
                    select company_id, id, first_name || '-acct' from e),
              u as (insert into app_user (company_id, employee_id, email, role)
                    select company_id, id, first_name || '@acme.test',
                           case when first_name = 'Hana' then 'hr_admin' else 'employee' end::user_role from e
                    returning id, employee_id)
         select (select u.id::text from u join e on e.id = u.employee_id where first_name = 'Ruth'),
                (select u.id::text from u join e on e.id = u.employee_id where first_name = 'Hana')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();
    let mine = export(&mut c, &ruth).await.unwrap().unwrap();
    let all: String = mine.files.iter().map(|f| f.1.as_str()).collect();
    assert!(all.contains("Ruth-acct"), "own bank number, in full");
    assert!(!all.contains("Hana"), "nothing of anyone else");
    assert_eq!(
        mine.files.iter().map(|f| f.0).collect::<Vec<_>>(),
        ["record.json", "history.json", "leave.json", "requests.json"]
    );
    let logged: i64 = sqlx::query_scalar(
        "select count(*) from sensitive_view where viewed_by = $1::uuid and field = 'bank_and_id'",
    )
    .bind(&ruth)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(logged, 1);
    // HR gets her own, not Ruth's
    let hers = export(&mut c, &hana).await.unwrap().unwrap();
    let all: String = hers.files.iter().map(|f| f.1.as_str()).collect();
    assert!(all.contains("Hana-acct") && !all.contains("Ruth"));
}
