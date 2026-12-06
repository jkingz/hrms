#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// Invites (#94): issuing, resending and accepting a one-time link.
use app::invites::{accept, company_of, info, issue, state};
use sqlx::PgPool;

/// A Company with HR admin Hana and Employee Ruth (no login); returns (Hana's User id, Ruth's id).
async fn setup(pool: &PgPool) -> (String, String) {
    sqlx::query_as(
        "with c as (insert into company (name) values ('Acme') returning id),
              h as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                    select id, 'Hana', 'Rao', 'hana@acme.test', '2025-01-01' from c returning id, company_id),
              r as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                    select id, 'Ruth', 'Alvarez', 'ruth@acme.test', '2025-01-01' from c returning id),
              u as (insert into app_user (company_id, employee_id, email, role)
                    select company_id, id, 'hana@acme.test', 'hr_admin' from h returning id)
         select u.id::text, r.id::text from u, r",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_link_works_once_and_resend_revokes_the_old_one(pool: PgPool) {
    let (hr, ruth) = setup(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(
        state(&mut c, &hr, &ruth).await.unwrap().unwrap().login,
        "none"
    );

    let first = issue(&mut c, &hr, &ruth).await.unwrap().unwrap();
    let s = state(&mut c, &hr, &ruth).await.unwrap().unwrap();
    assert_eq!((s.login.as_str(), s.expired), ("invited", false));
    // only the hash is stored
    let stored: i64 = sqlx::query_scalar("select count(*) from invite where token_hash = $1")
        .bind(first.as_bytes())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((first.len(), stored), (64, 0));
    assert_eq!(info(&mut c, &first).await.unwrap().unwrap().1, "Hana Rao");

    let second = issue(&mut c, &hr, &ruth).await.unwrap().unwrap();
    assert_ne!(first, second);
    assert!(
        company_of(&pool, &first).await.unwrap().is_none(),
        "revoked"
    );
    assert!(info(&mut c, &first).await.unwrap().is_none());

    let user = accept(&mut c, &second, "hash").await.unwrap().unwrap();
    let (email, role, hash): (String, String, String) = sqlx::query_as(
        "select email::text, role::text, password_hash from app_user where id = $1::uuid",
    )
    .bind(&user)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (&email[..], &role[..], &hash[..]),
        ("ruth@acme.test", "employee", "hash")
    );
    assert!(
        accept(&mut c, &second, "again").await.unwrap().is_none(),
        "used"
    );
    assert_eq!(
        state(&mut c, &hr, &ruth).await.unwrap().unwrap().login,
        "active"
    );
    let changes: i64 = sqlx::query_scalar("select count(*) from field_change")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(changes, 0);
}

#[sqlx::test(migrations = "../migrations")]
async fn expired_disabled_and_archived_links_are_refused(pool: PgPool) {
    let (hr, ruth) = setup(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let token = issue(&mut c, &hr, &ruth).await.unwrap().unwrap();

    sqlx::query("update invite set expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        company_of(&pool, &token).await.unwrap().is_none(),
        "expired"
    );
    assert!(accept(&mut c, &token, "h").await.unwrap().is_none());
    assert!(state(&mut c, &hr, &ruth).await.unwrap().unwrap().expired);

    // a Resend after expiry works
    let token = issue(&mut c, &hr, &ruth).await.unwrap().unwrap();
    sqlx::query("update app_user set disabled_at = now() where email = 'ruth@acme.test'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        accept(&mut c, &token, "h").await.unwrap().is_none(),
        "disabled User"
    );
    sqlx::query("update app_user set disabled_at = null")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "update employee set delete_after = '2030-01-01' where work_email = 'ruth@acme.test'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        info(&mut c, &token).await.unwrap().is_none(),
        "archived Employee"
    );
    assert!(accept(&mut c, &token, "h").await.unwrap().is_none());
}

#[sqlx::test(migrations = "../migrations")]
async fn only_hr_admins_invite_and_an_email_in_use_is_refused(pool: PgPool) {
    let (hr, ruth) = setup(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    // an enabled User in another Company already has Ruth's address
    sqlx::query(
        "with c as (insert into company (name) values ('Other') returning id),
              e as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                    select id, 'R', 'A', 'ruth@acme.test', '2025-01-01' from c returning id, company_id)
         insert into app_user (company_id, employee_id, email) select company_id, id, 'ruth@acme.test' from e",
    )
    .execute(&pool)
    .await
    .unwrap();
    let refused = issue(&mut c, &hr, &ruth).await.unwrap().unwrap_err();
    assert!(!refused.contains("Other"), "{refused}");
    let users: i64 = sqlx::query_scalar("select count(*) from app_user")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(users, 2, "nothing written");

    // Hana isn't refused for herself, but an Employee User is
    let emp: String = sqlx::query_scalar(
        "insert into app_user (company_id, employee_id, email, password_hash)
         select company_id, id, 'ruth2@acme.test', 'h' from employee where work_email = 'ruth@acme.test' and company_id = (select company_id from app_user where id = $1::uuid)
         returning id::text",
    )
    .bind(&hr)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(issue(&mut c, &emp, &ruth).await.unwrap().is_err());
    assert!(state(&mut c, &emp, &ruth).await.unwrap().is_none());
}

#[sqlx::test(migrations = "../migrations")]
async fn a_reset_link_sets_a_new_password_and_ends_other_sessions(pool: PgPool) {
    let (hr, ruth) = setup(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let first = issue(&mut c, &hr, &ruth).await.unwrap().unwrap();
    let user = accept(&mut c, &first, "old").await.unwrap().unwrap();
    sqlx::query(
        "insert into session (token_hash, user_id, expires_at) values ('\\x01', $1::uuid, now() + interval '1 hour')",
    )
    .bind(&user)
    .execute(&pool)
    .await
    .unwrap();

    // HR can reset an active User; the link says it resets, and an old invite link stays dead
    let reset = issue(&mut c, &hr, &ruth).await.unwrap().unwrap();
    assert!(info(&mut c, &reset).await.unwrap().unwrap().2);
    assert!(info(&mut c, &first).await.unwrap().is_none());
    accept(&mut c, &reset, "new").await.unwrap().unwrap();
    let (hash, sessions): (String, i64) = sqlx::query_as(
        "select (select password_hash from app_user where id = $1::uuid),
                (select count(*) from session where user_id = $1::uuid)",
    )
    .bind(&user)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((&hash[..], sessions), ("new", 0));
    assert!(
        accept(&mut c, &reset, "again").await.unwrap().is_none(),
        "used"
    );

    // HR admins reset each other; an Employee can't; a disabled login can't be reset
    assert!(
        issue(&mut c, &hr, &user).await.unwrap().is_err(),
        "no such Employee id"
    );
    assert!(
        issue(&mut c, &user, &ruth).await.unwrap().is_err(),
        "Employee"
    );
    sqlx::query("update app_user set disabled_at = now() where id = $1::uuid")
        .bind(&user)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        issue(&mut c, &hr, &ruth).await.unwrap().is_err(),
        "disabled"
    );
}
