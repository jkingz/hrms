#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// S7 approvals (#108): a decision writes the record and its history together, and can be undone.
use app::decide::{decide, decide_request, pending, review};
use app::tray::{mine, propose, send};
use sqlx::PgPool;

/// A Company with HR (Hana) and an Employee, Ruth, who has sent a new mobile; returns
/// (Hana's User, Ruth's User, Ruth's Employee id, the change's item id).
async fn sent(pool: &PgPool) -> (String, String, String, String) {
    let (hana, ruth, id) = company(pool).await;
    let mut c = pool.acquire().await.unwrap();
    propose(&mut c, &ruth, &id, "phone", "222")
        .await
        .unwrap()
        .unwrap();
    send(&mut c, &ruth, &id).await.unwrap().unwrap();
    let item = pending(&mut c, &hana).await.unwrap().unwrap().remove(0).id;
    (hana, ruth, id, item)
}

/// A Company with HR (Hana) and an Employee, Ruth: (Hana's User, Ruth's User, Ruth's Employee id).
async fn company(pool: &PgPool) -> (String, String, String) {
    sqlx::query_as(
        "with c as (insert into company (name) values ('Acme') returning id),
              e as (insert into employee (company_id, first_name, last_name, work_email, start_date, phone)
                    select id, n, 'X', n || '@acme.test', '2026-01-05', '111' from c, unnest('{Hana,Ruth}'::text[]) n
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

/// Ruth sends one Change request with a new mobile, personal email and address; returns
/// (Hana's User, Ruth's User, Ruth's Employee id, the request id, field → item id).
async fn sent_three(
    pool: &PgPool,
) -> (
    String,
    String,
    String,
    String,
    std::collections::HashMap<String, String>,
) {
    let (hana, ruth, id) = company(pool).await;
    let mut c = pool.acquire().await.unwrap();
    for (f, v) in [
        ("phone", "222"),
        ("personal_email", "ruth@home.test"),
        ("address", "1 Quay St"),
    ] {
        propose(&mut c, &ruth, &id, f, v).await.unwrap().unwrap();
    }
    send(&mut c, &ruth, &id).await.unwrap().unwrap();
    // setup only: the request and its items as the tray stored them
    let items: Vec<(String, String, String)> = sqlx::query_as(
        "select r.id::text, i.field, i.id::text from change_request r
         join change_request_item i on i.request_id = r.id where r.status = 'pending'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let request = items[0].0.clone();
    let items = items.into_iter().map(|(_, f, i)| (f, i)).collect();
    (hana, ruth, id, request, items)
}

/// Ruth's phone, personal email and address on record.
async fn record(pool: &PgPool) -> (String, Option<String>, Option<String>) {
    sqlx::query_as(
        "select phone, personal_email::text, address from employee where first_name = 'Ruth'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_request_is_refused_whole_when_one_change_cant_be_written(pool: PgPool) {
    let (hana, ruth, id) = company(&pool).await;
    let contact: String = sqlx::query_scalar(
        "insert into emergency_contact (company_id, employee_id, name, phone)
         select company_id, id, 'Sam', '333' from employee where first_name = 'Ruth' returning id::text",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();
    // the address is written first (fields in order), then the contact is gone
    for (f, v) in [
        ("address", "1 Quay St"),
        (&format!("contact:{contact}.name") as &str, "Sam Lee"),
    ] {
        propose(&mut c, &ruth, &id, f, v).await.unwrap().unwrap();
    }
    send(&mut c, &ruth, &id).await.unwrap().unwrap();
    sqlx::query("delete from emergency_contact")
        .execute(&pool)
        .await
        .unwrap();
    let request: String =
        sqlx::query_scalar("select id::text from change_request where status = 'pending'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let mut tx = pool.begin().await.unwrap(); // as a request's transaction
    let r = decide_request(&mut tx, &hana, &request, &[], &[])
        .await
        .unwrap()
        .unwrap();
    tx.commit().await.unwrap();
    assert!(r.is_err());
    assert_eq!(record(&pool).await.2, None);
    // still waiting, as one inbox item for both changes
    let waiting = pending(&mut c, &hana).await.unwrap().unwrap();
    assert_eq!((waiting.len(), waiting[0].count), (1, 2));
}

#[sqlx::test(migrations = "../migrations")]
async fn a_request_decided_already_or_declined_without_a_note_changes_nothing(pool: PgPool) {
    let (hana, ruth, _, request, items) = sent_three(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    // only HR decides
    assert!(
        decide_request(&mut c, &ruth, &request, &[], &[])
            .await
            .unwrap()
            .is_none()
    );
    let blank = [(items["phone"].clone(), " ".to_owned())];
    assert!(
        decide_request(&mut c, &hana, &request, &blank, &[])
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    assert_eq!(record(&pool).await.0, "111");
    decide_request(&mut c, &hana, &request, &[], &[])
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    // a second HR admin deciding the same request, from a page loaded before the first
    let again = decide_request(&mut c, &hana, &request, &[], &[])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.unwrap_err(), "This request was decided already.");
}

#[sqlx::test(migrations = "../migrations")]
async fn a_request_writes_what_hr_keeps_and_declines_the_rest_with_its_note(pool: PgPool) {
    let (hana, _, id, request, items) = sent_three(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let declined = [(
        items["personal_email"].clone(),
        "That's a work address".to_owned(),
    )];
    let done = decide_request(&mut c, &hana, &request, &declined, &[])
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!((done.approved, done.declined), (2, 1));
    assert_eq!(
        record(&pool).await,
        ("222".to_owned(), None, Some("1 Quay St".to_owned()))
    );
    // each written field has its history row, as the Employee's change HR approved
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "select field, changed_by_name, approved_by_name from field_change
         where entity = 'employee' and approved_by is not null order by field",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        [
            (
                "address".to_owned(),
                "Ruth X".to_owned(),
                "Hana X".to_owned()
            ),
            ("phone".to_owned(), "Ruth X".to_owned(), "Hana X".to_owned()),
        ]
    );
    // Ruth sees the note on the declined one, and nothing is left for HR
    let t = mine(&mut c, &id).await.unwrap();
    let email = t.decided.iter().find(|d| d.0 == "personal_email").unwrap();
    assert_eq!(
        (email.1.as_str(), email.2.as_deref()),
        ("declined", Some("That's a work address"))
    );
    assert!(pending(&mut c, &hana).await.unwrap().unwrap().is_empty());
}

async fn phone(pool: &PgPool) -> String {
    sqlx::query_scalar("select phone from employee where first_name = 'Ruth'")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn approving_writes_the_value_and_who_sent_and_approved_it(pool: PgPool) {
    let (hana, ruth, id, item) = sent(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let r = decide(&mut c, &hana, &item, "approve", "", false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.map(|r| r.1), Ok(true));
    assert_eq!(phone(&pool).await, "222");
    let (old, new, by, approved, source): (String, String, String, String, String) =
        sqlx::query_as(
            "select old_value, new_value, changed_by_name, approved_by_name, source::text
         from field_change where entity = 'employee' and field = 'phone'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!((old.as_str(), new.as_str()), ("111", "222"));
    assert_eq!(
        (by.as_str(), approved.as_str(), source.as_str()),
        ("Ruth X", "Hana X", "self_service")
    );
    // nothing is left to decide, and Ruth sees the approval
    assert!(pending(&mut c, &hana).await.unwrap().unwrap().is_empty());
    let t = mine(&mut c, &id).await.unwrap();
    assert!(t.pending.is_empty());
    assert_eq!(
        (t.decided[0].0.as_str(), t.decided[0].1.as_str()),
        ("phone", "approved")
    );
    // a second decision on the same item is refused
    let again = decide(&mut c, &hana, &item, "approve", "", false)
        .await
        .unwrap()
        .unwrap();
    assert!(again.is_err());
    // an Employee can't decide, and sees nothing of the queue
    assert!(
        decide(&mut c, &ruth, &item, "approve", "", false)
            .await
            .unwrap()
            .is_none()
    );
    assert!(pending(&mut c, &ruth).await.unwrap().is_none());
}

#[sqlx::test(migrations = "../migrations")]
async fn declining_needs_a_note_and_leaves_the_record_alone(pool: PgPool) {
    let (hana, _, id, item) = sent(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let r = decide(&mut c, &hana, &item, "decline", "  ", false)
        .await
        .unwrap()
        .unwrap();
    assert!(r.is_err());
    assert_eq!(pending(&mut c, &hana).await.unwrap().unwrap().len(), 1);
    decide(
        &mut c,
        &hana,
        &item,
        "decline",
        "Not a number we can call",
        false,
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    assert_eq!(phone(&pool).await, "111");
    let t = mine(&mut c, &id).await.unwrap();
    assert_eq!(t.decided[0].2.as_deref(), Some("Not a number we can call"));
}

#[sqlx::test(migrations = "../migrations")]
async fn undo_puts_the_decision_and_the_old_value_back(pool: PgPool) {
    let (hana, _, id, item) = sent(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    decide(&mut c, &hana, &item, "approve", "", false)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let r = decide(&mut c, &hana, &item, "undo", "", false)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.map(|r| r.1), Ok(false));
    assert_eq!(phone(&pool).await, "111");
    assert_eq!(pending(&mut c, &hana).await.unwrap().unwrap().len(), 1);
    assert!(mine(&mut c, &id).await.unwrap().decided.is_empty());
    // the revert is Hana's own change in the history
    let n: i64 = sqlx::query_scalar(
        "select count(*) from field_change where field = 'phone' and source = 'manual'
         and old_value = '222' and new_value = '111' and approved_by is null",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(n, 1);
    // a declined change goes back too; the record changed since an approval blocks its undo
    decide(&mut c, &hana, &item, "decline", "no", false)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    decide(&mut c, &hana, &item, "undo", "", false)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    decide(&mut c, &hana, &item, "approve", "", false)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    sqlx::query("update employee set phone = '333'")
        .execute(&pool)
        .await
        .unwrap();
    let r = decide(&mut c, &hana, &item, "undo", "", false)
        .await
        .unwrap()
        .unwrap();
    assert!(r.is_err());
    assert_eq!(phone(&pool).await, "333");
}

#[sqlx::test(migrations = "../migrations")]
async fn a_refused_approval_changes_nothing(pool: PgPool) {
    let (hana, ruth, id, _) = sent(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    // a contact that is gone: the change can't be written
    let item: String = sqlx::query_scalar(
        "insert into change_request_item (company_id, request_id, field, old_value, new_value)
         select company_id, id, 'contact:00000000-0000-0000-0000-000000000000.phone', '1', '2'
         from change_request where status = 'pending' returning id::text",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let r = decide(&mut c, &hana, &item, "approve", "", false)
        .await
        .unwrap()
        .unwrap();
    assert!(r.is_err());
    let (status, n): (String, i64) = sqlx::query_as(
        "select (select status::text from change_request_item where id::text = $1),
                (select count(*) from field_change where approved_by is not null)",
    )
    .bind(&item)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((status.as_str(), n), ("pending", 0));
    let _ = (ruth, id);
}

/// HR (Hana) changes Ruth's phone on the record after Ruth sent hers.
async fn hr_changes_the_phone(pool: &PgPool) {
    sqlx::query(
        "with e as (update employee set phone = '333' where first_name = 'Ruth' returning id, company_id)
         insert into field_change (company_id, employee_id, entity, entity_id, field, old_value, new_value,
                                   source, changed_by_name)
         select company_id, id, 'employee', id, 'phone', '111', '333', 'manual', 'Hana X' from e",
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Each phone row of Ruth's Field history: (old, new, overwrote_newer).
async fn phone_history(pool: &PgPool) -> Vec<(Option<String>, Option<String>, bool)> {
    sqlx::query_as(
        "select old_value, new_value, overwrote_newer from field_change
         where entity = 'employee' and field = 'phone' order by id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_stale_change_shows_the_conflict_and_is_approved_only_anyway(pool: PgPool) {
    let (hana, _, _, item) = sent(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    // not stale: no callout
    assert_eq!(
        pending(&mut c, &hana).await.unwrap().unwrap()[0].conflict,
        None
    );
    hr_changes_the_phone(&pool).await;
    let shown = pending(&mut c, &hana).await.unwrap().unwrap();
    assert_eq!(
        shown[0].conflict,
        Some(("Hana X".to_owned(), "333".to_owned()))
    );
    // a plain approval is refused and changes nothing
    let r = decide(&mut c, &hana, &item, "approve", "", false)
        .await
        .unwrap()
        .unwrap();
    assert!(r.unwrap_err().starts_with("This changed on the record"));
    assert_eq!(phone(&pool).await, "333");
    // approving anyway writes it and marks the overwrite in history
    decide(&mut c, &hana, &item, "approve", "", true)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(phone(&pool).await, "222");
    let s = |v: &str| Some(v.to_owned());
    assert_eq!(
        phone_history(&pool).await,
        [(s("111"), s("333"), false), (s("333"), s("222"), true)]
    );
    // undo puts back the newer value it replaced, not the one Ruth's change was made against
    decide(&mut c, &hana, &item, "undo", "", false)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(phone(&pool).await, "333");
}

/// The inbox checks its changes together (#225): each is compared with its own field, on its own
/// Employee's record.
#[sqlx::test(migrations = "../migrations")]
async fn several_waiting_changes_each_show_their_own_conflict_or_file(pool: PgPool) {
    let (hana, _, _) = company(&pool).await;
    // one request each: old value, then what the record holds
    sqlx::raw_sql(
        r#"insert into employee (company_id, first_name, last_name, work_email, start_date, phone, date_of_birth)
           select id, n, 'X', n || '@acme.test', '2026-01-05', '111', '1990-02-03'
           from company, unnest('{Ana,Ben,Cy,Dee,Eve,Fay,Gus}'::text[]) n;
           insert into employee_sensitive (employee_id, company_id, bank_account_number)
           select id, company_id, '5550001234' from employee where first_name = 'Dee';
           insert into emergency_contact (company_id, employee_id, name, phone)
           select company_id, id, 'Mum', '999' from employee where first_name = 'Eve';
           insert into field_change (company_id, employee_id, entity, entity_id, field, new_value, source, changed_by_name)
           select company_id, id, 'employee', id, 'phone', '111', 'manual', first_name || '''s editor' from employee;
           create temp table w as
           select e.id as employee, e.company_id, gen_random_uuid() as request, v.* from employee e join (values
             ('Ana', 'phone', '111', '222'), ('Ben', 'phone', '000', '222'), ('Cy', 'date_of_birth', '1990-02-03', '1991-01-01'),
             ('Dee', 'bank_account_number', '', '5550009999'), ('Eve', 'contact:', '888', '777'),
             ('Fay', 'contact:00000000-0000-0000-0000-000000000000.phone', '888', '777'),
             ('Gus', 'document:x', null, '{"kind": "Visa", "filename": "visa.png", "mime": "image/png", "sensitive": true}'))
             v(name, field, old, new) on v.name = e.first_name;
           update w set field = 'contact:' || (select id from emergency_contact) || '.phone' where name = 'Eve';
           insert into change_request (id, company_id, employee_id, submitted_at)
           select request, company_id, employee, '2026-02-01'::timestamptz + ascii(name) * interval '1 minute' from w;
           insert into change_request_item (company_id, request_id, field, old_value, new_value)
           select company_id, request, field, old, new from w;
           drop table w"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut c = pool.acquire().await.unwrap();
    let got = pending(&mut c, &hana).await.unwrap().unwrap();
    let got: Vec<_> = got
        .iter()
        .map(|a| {
            let conflict = a
                .conflict
                .as_ref()
                .map(|(who, now)| (who.as_str(), now.as_str()));
            (a.first.as_str(), conflict, a.file.is_some())
        })
        .collect();
    assert_eq!(
        got,
        [
            ("Ana", None, false),
            ("Ben", Some(("Ben's editor", "111")), false),
            ("Cy", None, false),
            ("Dee", Some(("Someone", "•••• 1234")), false),
            ("Eve", Some(("Someone", "999")), false),
            // the contact is gone, so there is nothing to compare
            ("Fay", None, false),
            ("Gus", None, true),
        ]
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn declining_a_stale_change_is_unaffected(pool: PgPool) {
    let (hana, _, _, item) = sent(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    hr_changes_the_phone(&pool).await;
    decide(
        &mut c,
        &hana,
        &item,
        "decline",
        "We have a newer one",
        false,
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    assert_eq!(phone(&pool).await, "333");
    assert_eq!(phone_history(&pool).await.len(), 1);
}

#[sqlx::test(migrations = "../migrations")]
async fn a_request_with_a_stale_change_is_refused_whole_unless_kept_anyway(pool: PgPool) {
    let (hana, _, _, request, items) = sent_three(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    hr_changes_the_phone(&pool).await;
    // S12 shows the callout on the phone only
    let r = review(&mut c, &hana, &request)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let conflicts: Vec<_> = r.items.iter().filter_map(|i| i.conflict.clone()).collect();
    assert_eq!(conflicts, [("Hana X".to_owned(), "333".to_owned())]);
    let refused = decide_request(&mut c, &hana, &request, &[], &[])
        .await
        .unwrap()
        .unwrap();
    assert!(refused.is_err());
    assert_eq!(record(&pool).await, ("333".to_owned(), None, None));
    decide_request(&mut c, &hana, &request, &[], &[items["phone"].clone()])
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(record(&pool).await.0, "222");
    assert!(phone_history(&pool).await.last().unwrap().2);
}

/// The Notifications in the Company: (User, kind, what it says).
async fn notes(pool: &PgPool) -> Vec<(String, String, String)> {
    sqlx::query_as("select user_id::text, kind, body from notification order by created_at")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_decision_notifies_whoever_sent_it_and_an_undo_takes_it_back(pool: PgPool) {
    let (hana, ruth, _, item) = sent(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    decide(&mut c, &hana, &item, "approve", "", false)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let approved = (
        "change_approved".to_owned(),
        "Mobile phone approved.".to_owned(),
    );
    assert_eq!(notes(&pool).await, [(ruth.clone(), approved.0, approved.1)]);
    decide(&mut c, &hana, &item, "undo", "", false)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(notes(&pool).await, []);
    decide(
        &mut c,
        &hana,
        &item,
        "decline",
        "Use your own number",
        false,
    )
    .await
    .unwrap()
    .unwrap()
    .unwrap();
    assert_eq!(
        notes(&pool).await,
        [(
            ruth,
            "change_declined".to_owned(),
            "Mobile phone declined: Use your own number".to_owned()
        )]
    );
}
