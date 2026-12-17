#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
// M6 Payroll (#189): S16's rows for a Pay period, against Postgres.
use app::export_history::{download, exports};
use app::payroll::{
    Readiness, Row, default_mapping, groups,
    store::{Export, columns, due, export, mapping, next_due, readiness, save_mapping},
};
use sqlx::PgPool;

/// Acme for November 2026. Hana (HR admin); Ana is a Starter on the 10th with no bank account;
/// Ben is a Leaver on the 28th, already archived; Dan's pay changes on the 15th (and again in
/// December); Tom has no pay; Gone left in October and Next starts in December.
/// Returns (Hana's User, Dan's User).
async fn acme(pool: &PgPool) -> (String, String) {
    sqlx::raw_sql(
        "insert into company (name) values ('Acme');
         insert into employee (company_id, first_name, last_name, work_email, start_date, end_date, delete_after)
         select c.id, v.n, 'X', v.n || '@acme.test', v.s::date, v.e::date, v.d::date from company c,
           (values ('Ana', '2026-11-10', null, null), ('Ben', '2024-01-01', '2026-11-28', '2032-11-28'),
                   ('Dan', '2024-01-01', null, null), ('Gone', '2024-01-01', '2026-10-31', '2032-10-31'),
                   ('Hana', '2024-01-01', null, null), ('Next', '2026-12-01', null, null),
                   ('Tom', '2024-01-01', null, null)) v(n, s, e, d);
         insert into pay_rate (company_id, employee_id, amount, frequency, effective_date)
         select e.company_id, e.id, v.a, 'monthly', v.d::date from employee e join
           (values ('Ana', 3900, '2026-11-10'), ('Ben', 3300, '2024-01-01'),
                   ('Dan', 7000, '2024-01-01'), ('Dan', 7200, '2026-11-15'), ('Dan', 7300, '2026-12-01'),
                   ('Hana', 5000, '2024-01-01')) v(n, a, d) on v.n = e.first_name;
         insert into employee_sensitive (employee_id, company_id, bank_account_number)
         select id, company_id, '55501234' || length(first_name) from employee where first_name <> 'Ana';
         insert into app_user (company_id, employee_id, email, role)
         select company_id, id, work_email,
                case first_name when 'Hana' then 'hr_admin' else 'employee' end::user_role
         from employee where first_name in ('Hana', 'Dan')",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query_as(
        "select (select id::text from app_user where email = 'Hana@acme.test'),
                (select id::text from app_user where email = 'Dan@acme.test')",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn november(pool: &PgPool, user: &str) -> Readiness {
    let mut c = pool.acquire().await.unwrap();
    readiness(&mut c, user, "2026-11").await.unwrap().unwrap()
}

fn row<'a>(r: &'a Readiness, first: &str) -> &'a Row {
    r.rows
        .iter()
        .find(|x| x.name == format!("{first} X"))
        .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_pay_period_holds_everyone_employed_in_it_with_starters_and_leavers(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    let r = november(&pool, &hana).await;
    assert_eq!(r.month, "2026-11-01");
    let names: Vec<&str> = r.rows.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Ana X", "Ben X", "Dan X", "Hana X", "Tom X"]);
    assert_eq!(row(&r, "Ana").starter.as_deref(), Some("2026-11-10"));
    assert_eq!(row(&r, "Ben").leaver.as_deref(), Some("2026-11-28"));
    let hana = row(&r, "Hana");
    assert_eq!(
        (hana.starter.as_deref(), hana.leaver.as_deref()),
        (None, None)
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn pay_and_bank_are_masked_and_pay_changes_are_the_ones_inside_the_period(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    let r = november(&pool, &hana).await;
    let dan = row(&r, "Dan");
    assert_eq!(dan.pay.as_deref(), Some("a month"));
    assert_eq!(
        dan.pay_changes,
        ["2026-11-15"],
        "not the earlier rate, nor December's"
    );
    assert!(
        row(&r, "Ana").pay_changes.is_empty(),
        "a first rate isn't a change"
    );
    assert_eq!(row(&r, "Tom").pay, None, "no pay on record");
    assert_eq!(row(&r, "Ana").bank, None, "no bank account");
    assert_eq!(dan.bank.as_deref(), Some("•••• 2343"));
    // everything the server function sends is in here
    let sent = format!("{r:?}");
    for secret in [
        "55501234", "3900.00", "7000.00", "7200.00", "7300.00", "5000.00", "3300.00",
    ] {
        assert!(!sent.contains(secret), "{secret} reaches the page");
    }
}

#[sqlx::test(migrations = "../migrations")]
async fn unpaid_days_are_this_months_approved_ones_and_pending_leave_is_listed(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    // approved over the month boundary: 1 Unpaid day in November, 2 in December
    sqlx::raw_sql(
        "insert into leave_type (company_id, name, paid) select id, 'Unpaid', false from company;
         insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days, unpaid_days, status, decision_reason)
         select e.company_id, e.id, t.id, v.s::date, v.e::date, v.d, v.d, v.st::leave_status, 'no'
         from employee e join leave_type t on t.company_id = e.company_id,
           (values ('2026-11-30', '2026-12-02', 3, 'approved'), ('2026-11-09', '2026-11-10', 2, 'pending'),
                   ('2026-11-16', '2026-11-16', 1, 'declined'), ('2026-12-07', '2026-12-07', 1, 'pending')) v(s, e, d, st)
         where e.first_name = 'Tom';
         insert into leave_request_month (company_id, request_id, month, days, unpaid_days)
         select company_id, id, m::date, d, d from leave_request,
           lateral (values (date_trunc('month', start_date), case when status = 'approved' then 1 else days end),
                           (date_trunc('month', end_date), case when status = 'approved' then 2 else 0 end)) v(m, d)
         where d > 0",
    )
    .execute(&pool)
    .await
    .unwrap();
    let pending: String = sqlx::query_scalar(
        "select id::text from leave_request where status = 'pending' and start_date = '2026-11-09'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let r = november(&pool, &hana).await;
    let tom = row(&r, "Tom");
    assert!(
        (tom.unpaid_days - 1.0).abs() < f64::EPSILON,
        "{}",
        tom.unpaid_days
    );
    assert_eq!(tom.pending_leave, [pending]);
    assert!(row(&r, "Dan").unpaid_days.abs() < f64::EPSILON);
}

#[sqlx::test(migrations = "../migrations")]
async fn only_an_hr_admin_sees_it_and_a_bad_month_means_this_one(pool: PgPool) {
    let (hana, dan) = acme(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    assert!(readiness(&mut c, &dan, "2026-11").await.unwrap().is_none());
    let now = readiness(&mut c, &hana, "next month")
        .await
        .unwrap()
        .unwrap();
    assert!(
        now.month.len() == 10 && now.month.ends_with("-01"),
        "{}",
        now.month
    );
}

fn pairs(p: &[(&str, &str)]) -> Vec<(String, String)> {
    p.iter()
        .map(|(k, h)| ((*k).to_owned(), (*h).to_owned()))
        .collect()
}

#[sqlx::test(migrations = "../migrations")]
async fn the_first_export_asks_for_the_mapping_and_later_ones_use_it(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    assert!(matches!(
        export(&mut c, &hana, "2026-11", true).await.unwrap(),
        Some(Export::Mapping)
    ));
    assert!(!november(&pool, &hana).await.mapped);
    // headers, order and a subset apply; a header HR types is escaped like any cell
    let map = pairs(&[
        ("unpaid_days", "Days"),
        ("name", "=Who"),
        ("bank_account_number", "Acct"),
    ]);
    assert_eq!(
        save_mapping(&mut c, &hana, &map).await.unwrap(),
        Some(Ok(()))
    );
    assert!(november(&pool, &hana).await.mapped);
    let Some(Export::File(month, csv)) = export(&mut c, &hana, "2026-11", true).await.unwrap()
    else {
        panic!("no file");
    };
    assert_eq!(month, "2026-11");
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "\u{feff}\"Days\",\"'=Who\",\"Acct\"");
    assert!(lines[1].ends_with(",\"Ana X\",\"\""), "{}", lines[1]);
    assert!(
        lines[3].ends_with(",\"Dan X\",\"555012343\""),
        "{}",
        lines[3]
    );
    let (cols, width): (String, i32) =
        sqlx::query_as("select columns::text, jsonb_array_length(rows -> 0) from payroll_export")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(cols, r#"["Days", "=Who", "Acct"]"#);
    assert_eq!(width, 3);
}

#[sqlx::test(migrations = "../migrations")]
async fn a_bad_mapping_is_refused_and_a_good_one_is_recorded(pool: PgPool) {
    let (hana, dan) = acme(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let long = "x".repeat(81);
    for bad in [
        pairs(&[]),
        pairs(&[("nope", "A")]),
        pairs(&[("name", "A"), ("name", "B")]),
        pairs(&[("name", "")]),
        pairs(&[("name", "two\nlines")]),
        pairs(&[("name", &long)]),
    ] {
        let r = save_mapping(&mut c, &hana, &bad).await.unwrap();
        assert!(matches!(r, Some(Err(_))), "{bad:?}");
    }
    assert_eq!(mapping(&mut c).await.unwrap(), None);
    assert_eq!(
        save_mapping(&mut c, &dan, &pairs(&[("name", "A")]))
            .await
            .unwrap(),
        None
    );
    assert!(columns(&mut c, &dan, "2026-11").await.unwrap().is_none());
    save_mapping(&mut c, &hana, &pairs(&[("name", "A")]))
        .await
        .unwrap();
    save_mapping(&mut c, &hana, &pairs(&[("name", "B"), ("job_title", "C")]))
        .await
        .unwrap();
    let log: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "select old_value, new_value from field_change where entity = 'column_mapping' order by id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let want = |o: Option<&str>, n: &str| (o.map(str::to_owned), Some(n.to_owned()));
    assert_eq!(log, [want(None, "A"), want(Some("A"), "B, C")]);
}

#[sqlx::test(migrations = "../migrations")]
async fn the_preview_row_is_masked_and_the_default_comes_first(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    let s = columns(&mut c, &hana, "2026-11").await.unwrap().unwrap();
    assert!(!s.saved);
    assert_eq!((s.rows.len(), s.preview.len()), (16, 16));
    assert!(s.rows.iter().all(|r| r.include.is_some()));
    assert_eq!(s.preview[0], ("Name".to_owned(), "Ana X".to_owned()));
    let sent = format!("{s:?}");
    for secret in ["55501234", "3900", "7200", "5000"] {
        assert!(!sent.contains(secret), "{secret} reaches the page");
    }
    // a saved subset leads, the rest follow unticked
    save_mapping(&mut c, &hana, &pairs(&[("tax_id", "Tax")]))
        .await
        .unwrap();
    let s = columns(&mut c, &hana, "2026-11").await.unwrap().unwrap();
    assert!(s.saved);
    assert_eq!(s.rows[0].source, "tax_id");
    assert_eq!(s.rows.iter().filter(|r| r.include.is_some()).count(), 1);
    assert_eq!(s.preview, [("Tax".to_owned(), "••••".to_owned())]);
}

/// Saves the default mapping and makes November's Export; returns its id.
async fn export_november(pool: &PgPool, hana: &str) -> String {
    let mut c = pool.acquire().await.unwrap();
    save_mapping(&mut c, hana, &default_mapping())
        .await
        .unwrap();
    assert!(matches!(
        export(&mut c, hana, "2026-11", true).await.unwrap(),
        Some(Export::File(..))
    ));
    sqlx::query_scalar("select id::text from payroll_export order by exported_at desc limit 1")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../migrations")]
async fn s16_marks_what_changed_since_the_last_export_and_keeps_masked_values_off_the_page(
    pool: PgPool,
) {
    let (hana, _) = acme(&pool).await;
    assert!(
        november(&pool, &hana).await.base.is_none(),
        "nothing to compare with yet"
    );
    export_november(&pool, &hana).await;
    let r = november(&pool, &hana).await;
    assert!(
        r.base
            .as_ref()
            .is_some_and(|b| b.same_period && b.month == "2026-11")
    );
    assert!(r.rows.iter().all(|p| p.changes.is_empty() && !p.is_new));
    sqlx::raw_sql(
        "update employee set job_title = 'Lead' where first_name = 'Dan';
         update employee_sensitive set bank_account_number = '99900000'
         where employee_id = (select id from employee where first_name = 'Dan');
         insert into employee (company_id, first_name, last_name, work_email, start_date)
         select id, 'Eve', 'X', 'eve@acme.test', '2026-11-20' from company",
    )
    .execute(&pool)
    .await
    .unwrap();
    let r = november(&pool, &hana).await;
    let dan = row(&r, "Dan");
    assert_eq!(groups(&dan.changes), ["Person", "Bank account"]);
    let job = &dan.changes[0];
    assert_eq!(
        (job.field.as_str(), job.old.as_deref(), job.new.as_deref()),
        ("job_title", Some(""), Some("Lead"))
    );
    let bank = &dan.changes[1];
    assert!(
        bank.old.is_none() && bank.new.is_none(),
        "bank values stay on the server"
    );
    assert!(row(&r, "Eve").is_new);
    assert!(row(&r, "Hana").changes.is_empty() && !row(&r, "Hana").is_new);
    let sent = format!("{r:?}");
    for secret in ["99900000", "55501234", "7200", "7000"] {
        assert!(!sent.contains(secret), "{secret} reaches the page");
    }
}

#[sqlx::test(migrations = "../migrations")]
async fn a_later_period_is_compared_with_the_latest_earlier_export(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    export_november(&pool, &hana).await;
    let mut c = pool.acquire().await.unwrap();
    let r = readiness(&mut c, &hana, "2026-12").await.unwrap().unwrap();
    let base = r.base.as_ref().unwrap();
    assert_eq!((base.month.as_str(), base.same_period), ("2026-11", false));
    // December's rate is 7300, November's file held 7200
    let dan = row(&r, "Dan");
    assert!(groups(&dan.changes).contains(&"Pay"));
    assert!(
        dan.changes
            .iter()
            .all(|c| c.old.is_none() || c.field != "pay")
    );
    assert!(row(&r, "Next").is_new);
    // an earlier period has nothing before it
    assert!(
        readiness(&mut c, &hana, "2026-10")
            .await
            .unwrap()
            .unwrap()
            .base
            .is_none()
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn s18_lists_exports_flags_changes_and_downloads_the_saved_rows(pool: PgPool) {
    let (hana, dan) = acme(&pool).await;
    let mut c = pool.acquire().await.unwrap();
    assert!(exports(&mut c, &hana).await.unwrap().unwrap().is_empty());
    let first = export_november(&pool, &hana).await;
    let list = exports(&mut c, &hana).await.unwrap().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (
            list[0].month.as_str(),
            list[0].rows,
            list[0].latest,
            list[0].changes
        ),
        ("2026-11", 5, true, Some(0))
    );
    sqlx::query("update employee set job_title = 'Lead' where first_name = 'Dan'")
        .execute(&pool)
        .await
        .unwrap();
    let list = exports(&mut c, &hana).await.unwrap().unwrap();
    assert_eq!(list[0].changes, Some(1));
    let second = export_november(&pool, &hana).await;
    let list = exports(&mut c, &hana).await.unwrap().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(
        (list[0].id.as_str(), list[0].latest, list[0].changes),
        (second.as_str(), true, Some(0))
    );
    assert_eq!(
        (list[1].id.as_str(), list[1].latest, list[1].changes),
        (first.as_str(), false, None)
    );
    // each Export comes back as it was saved, and each download is in the Access log
    let (month, old) = download(&mut c, &hana, &first).await.unwrap().unwrap();
    let (_, new) = download(&mut c, &hana, &second).await.unwrap().unwrap();
    assert_eq!(month, "2026-11");
    assert!(old.starts_with('\u{feff}') && !old.contains("Lead"));
    assert!(new.contains("\"Lead\""));
    let logged: i64 = sqlx::query_scalar(
        "select count(*) from sensitive_view where field = 'payroll_export_again' and employee_id is null",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(logged, 2);
    // only an HR admin; and an Export that isn't there is nothing
    assert!(exports(&mut c, &dan).await.unwrap().is_none());
    assert!(download(&mut c, &dan, &first).await.unwrap().is_none());
    let nothing = "00000000-0000-0000-0000-000000000000";
    assert!(download(&mut c, &hana, nothing).await.unwrap().is_none());
}

/// Saves the default mapping once, then makes the Export of `month`; returns its lines.
async fn exported(pool: &PgPool, hana: &str, month: &str) -> Vec<String> {
    let mut c = pool.acquire().await.unwrap();
    if mapping(&mut c).await.unwrap().is_none() {
        save_mapping(&mut c, hana, &default_mapping())
            .await
            .unwrap();
    }
    let Some(Export::File(_, csv)) = export(&mut c, hana, month, true).await.unwrap() else {
        panic!("no file");
    };
    csv.lines().map(str::to_owned).collect()
}

/// A rate entered now, so after every Export made so far.
async fn rate(pool: &PgPool, first: &str, amount: i32, from: &str) {
    sqlx::query(
        "insert into pay_rate (company_id, employee_id, amount, frequency, effective_date)
         select company_id, id, $2, 'monthly', $3::date from employee where first_name = $1",
    )
    .bind(first)
    .bind(amount)
    .bind(from)
    .execute(pool)
    .await
    .unwrap();
}

/// The adjustment lines of a file: a new rate with no rate in force beside it.
fn lines_of<'a>(file: &'a [String], first: &str) -> Vec<&'a str> {
    let start = format!("\"{first} X\",\"\",\"\",");
    file.iter()
        .filter(|l| l.starts_with(&start))
        .map(String::as_str)
        .collect()
}

#[sqlx::test(migrations = "../migrations")]
async fn a_back_dated_pay_change_is_one_line_in_the_next_export_and_never_again(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    exported(&pool, &hana, "2026-09").await;
    exported(&pool, &hana, "2026-10").await;
    rate(&pool, "Hana", 5200, "2026-10-01").await; // one period back
    rate(&pool, "Dan", 6900, "2026-09-15").await; // two back
    let r = november(&pool, &hana).await;
    assert_eq!(row(&r, "Hana").back_dated, ["2026-10-01"]);
    assert_eq!(row(&r, "Dan").back_dated, ["2026-09-15"]);
    assert_eq!(
        row(&r, "Dan").pay_changes,
        ["2026-11-15"],
        "a change inside the period isn't back-dated"
    );
    let sent = format!("{r:?}");
    assert!(!sent.contains("5200") && !sent.contains("5,200") && !sent.contains("6,900"));
    let hana_line = "\"Hana X\",\"\",\"\",\"monthly\",\"5,000.00\",\"5,200.00\",\"2026-10-01\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\",\"\"";
    let nov = exported(&pool, &hana, "2026-11").await;
    assert_eq!(lines_of(&nov, "Hana"), [hana_line]);
    assert_eq!(lines_of(&nov, "Dan").len(), 1);
    // exporting that period again keeps them; the period after doesn't have them
    let again = exported(&pool, &hana, "2026-11").await;
    assert_eq!(lines_of(&again, "Hana"), [hana_line]);
    let dec = exported(&pool, &hana, "2026-12").await;
    assert!(lines_of(&dec, "Hana").is_empty() && lines_of(&dec, "Dan").is_empty());
    assert!(
        row(&november(&pool, &hana).await, "Hana")
            .changes
            .is_empty(),
        "the lines don't count as changes to the rows"
    );
    let mut c = pool.acquire().await.unwrap();
    let r = readiness(&mut c, &hana, "2026-12").await.unwrap().unwrap();
    assert!(r.rows.iter().all(|p| p.back_dated.is_empty()));
}

#[sqlx::test(migrations = "../migrations")]
async fn exporting_the_old_period_again_only_informs_and_a_leaver_is_still_paid(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    exported(&pool, &hana, "2026-10").await;
    rate(&pool, "Hana", 5200, "2026-10-01").await;
    rate(&pool, "Ben", 3400, "2026-10-01").await;
    let mut c = pool.acquire().await.unwrap();
    assert_eq!(
        exports(&mut c, &hana).await.unwrap().unwrap()[0].changes,
        Some(2),
        "October counts them"
    );
    let oct = exported(&pool, &hana, "2026-10").await;
    assert!(lines_of(&oct, "Hana").is_empty());
    // Ben left in November, so December has no row for them, only the adjustment
    let dec = exported(&pool, &hana, "2026-12").await;
    assert_eq!(lines_of(&dec, "Ben").len(), 1);
    assert_eq!(dec.iter().filter(|l| l.starts_with("\"Ben X\"")).count(), 1);
    let r = readiness(&mut c, &hana, "2026-12").await.unwrap().unwrap();
    let ben = row(&r, "Ben");
    assert!(ben.gone && ben.leaver.is_none());
}

#[sqlx::test(migrations = "../migrations")]
async fn a_mapping_without_new_pay_leaves_the_adjustment_for_a_later_export(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    exported(&pool, &hana, "2026-10").await;
    rate(&pool, "Hana", 5200, "2026-10-01").await;
    let mut c = pool.acquire().await.unwrap();
    save_mapping(&mut c, &hana, &pairs(&[("name", "Name")]))
        .await
        .unwrap();
    assert_eq!(exported(&pool, &hana, "2026-11").await.len(), 6);
    let r = readiness(&mut c, &hana, "2026-12").await.unwrap().unwrap();
    assert_eq!(row(&r, "Hana").back_dated, ["2026-10-01"]);
}

/// The months pinned to the inbox at the instant `at`.
async fn pinned(pool: &PgPool, hana: &str, at: &str) -> Vec<(String, i64)> {
    let mut c = pool.acquire().await.unwrap();
    let due = due(&mut c, hana, Some(at)).await.unwrap().unwrap();
    due.into_iter().map(|d| (d.month, d.days_left)).collect()
}

async fn founded(pool: &PgPool, at: &str) {
    sqlx::query("update company set created_at = $1::timestamptz, time_zone = 'Pacific/Auckland'")
        .bind(at)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "../migrations")]
async fn payroll_is_pinned_from_5_days_before_period_end_until_it_is_exported(pool: PgPool) {
    let (hana, dan) = acme(&pool).await;
    founded(&pool, "2026-11-01 00:00Z").await;
    assert!(pinned(&pool, &hana, "2026-11-24 00:00Z").await.is_empty());
    // the 24th in UTC is already the 25th where the Company is
    assert_eq!(
        pinned(&pool, &hana, "2026-11-24 12:00Z").await,
        [("2026-11".to_owned(), 5)]
    );
    // not exported, it stays after the period has closed
    assert_eq!(
        pinned(&pool, &hana, "2026-12-02 00:00Z").await,
        [("2026-11".to_owned(), -2)]
    );
    let mut c = pool.acquire().await.unwrap();
    assert!(due(&mut c, &dan, None).await.unwrap().is_none());
    exported(&pool, &hana, "2026-11").await;
    assert!(pinned(&pool, &hana, "2026-12-02 00:00Z").await.is_empty());
}

#[sqlx::test(migrations = "../migrations")]
async fn a_company_founded_after_a_periods_window_opened_is_not_asked_for_it(pool: PgPool) {
    let (hana, _) = acme(&pool).await;
    founded(&pool, "2026-11-25 00:00Z").await;
    assert!(pinned(&pool, &hana, "2026-11-28 00:00Z").await.is_empty());
    assert!(pinned(&pool, &hana, "2026-12-02 00:00Z").await.is_empty());
    assert_eq!(
        pinned(&pool, &hana, "2026-12-27 00:00Z").await,
        [("2026-12".to_owned(), 4)]
    );
}

#[sqlx::test(migrations = "../migrations")]
async fn coming_up_names_the_next_period_to_open(pool: PgPool) {
    let (hana, dan) = acme(&pool).await;
    founded(&pool, "2026-11-01 00:00Z").await;
    let mut c = pool.acquire().await.unwrap();
    let next = |m: &str, on: &str| Some(Some((m.to_owned(), on.to_owned())));
    let at = Some("2026-11-10 00:00Z");
    let got = next_due(&mut c, &hana, at).await.unwrap();
    assert_eq!(got, next("2026-11", "2026-11-25"));
    // exported early, November is done with
    exported(&pool, &hana, "2026-11").await;
    let got = next_due(&mut c, &hana, at).await.unwrap();
    assert_eq!(got, next("2026-12", "2026-12-26"));
    assert!(next_due(&mut c, &dan, at).await.unwrap().is_none());
}
