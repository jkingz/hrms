#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// The changes tray (#107): what a proposed edit stores, and that nothing reaches the record.
use app::tray::{mine, propose, send};
use sqlx::PgPool;

/// A Company with one Employee, Ruth, who has a User; returns (her User id, her Employee id).
async fn ruth(pool: &PgPool) -> (String, String) {
    sqlx::query_as(
        "with c as (insert into company (name) values ('Acme') returning id),
              e as (insert into employee (company_id, first_name, last_name, work_email, start_date, phone)
                    select id, 'Ruth', 'Alvarez', 'ruth@acme.test', '2026-01-05', '111' from c
                    returning id, company_id),
              u as (insert into app_user (company_id, employee_id, email)
                    select company_id, id, 'ruth@acme.test' from e returning id)
         select u.id::text, e.id::text from u, e",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_change_is_stored_against_the_current_value_and_editing_it_again_updates_it(
    pool: PgPool,
) {
    let (user, id) = ruth(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(
        propose(&mut c, &user, &id, "phone", " 222 ").await.unwrap(),
        Ok(())
    );
    assert_eq!(
        propose(&mut c, &user, &id, "phone", "333").await.unwrap(),
        Ok(())
    );
    let t = mine(&mut c, &id).await.unwrap();
    assert_eq!(t.draft, [("phone".to_owned(), Some("333".to_owned()))]);
    let (items, was): (i64, Option<String>) =
        sqlx::query_as("select count(*), max(old_value) from change_request_item")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((items, was.as_deref()), (1, Some("111")));
    // each save is audited, and the record itself is untouched
    let (audit, phone): (i64, String) = sqlx::query_as(
        "select (select count(*) from field_change where entity = 'change_request_item'
                 and source = 'self_service'), (select phone from employee)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((audit, phone.as_str()), (2, "111"));
    // typing back what's on record takes it out of the tray
    assert_eq!(
        propose(&mut c, &user, &id, "phone", "111").await.unwrap(),
        Ok(())
    );
    assert!(mine(&mut c, &id).await.unwrap().draft.is_empty());
}

#[sqlx::test(migrations = "../migrations")]
async fn sending_makes_the_draft_pending_and_a_pending_field_is_not_changed_again(pool: PgPool) {
    let (user, id) = ruth(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    assert!(
        send(&mut c, &user, &id).await.unwrap().is_err(),
        "nothing to send"
    );
    propose(&mut c, &user, &id, "address", "1 High St")
        .await
        .unwrap()
        .unwrap();
    propose(&mut c, &user, &id, "contact:new.name", "Ana")
        .await
        .unwrap()
        .unwrap();
    propose(&mut c, &user, &id, "contact:new.phone", "444")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(send(&mut c, &user, &id).await.unwrap(), Ok(3));
    let t = mine(&mut c, &id).await.unwrap();
    assert!(t.draft.is_empty());
    assert_eq!(t.pending.len(), 3);
    assert_eq!(t.pending[0].0, "address");
    assert!(
        propose(&mut c, &user, &id, "address", "2 High St")
            .await
            .unwrap()
            .is_err()
    );
    // a new draft after sending is a second request, and the record still hasn't changed
    propose(&mut c, &user, &id, "phone", "222")
        .await
        .unwrap()
        .unwrap();
    let (requests, address, contacts): (i64, Option<String>, i64) = sqlx::query_as(
        "select (select count(*) from change_request), (select address from employee),
                (select count(*) from emergency_contact)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((requests, address, contacts), (2, None, 0));
}

#[sqlx::test(migrations = "../migrations")]
async fn a_bad_value_or_field_is_refused_with_nothing_written(pool: PgPool) {
    let (user, id) = ruth(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    for (field, v) in [
        ("personal_email", "nope"),
        ("date_of_birth", "2026-02-30"),
        ("phone", ""),
        ("job_title", "CEO"),
        ("contact:00000000-0000-0000-0000-000000000000.phone", "1"),
    ] {
        assert!(
            propose(&mut c, &user, &id, field, v)
                .await
                .unwrap()
                .is_err(),
            "{field}"
        );
    }
    let n: i64 = sqlx::query_scalar("select count(*) from change_request")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}
