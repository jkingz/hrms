//! People (M3): adding an Employee (S11, #67), their profile (S9), editing it in place (#69) and
//! their pay series (#70, #71) and Bank and ID (#72).
//! Server only.

use crate::auth::valid_email;
use crate::format::{date, money, parse_amount, parse_date};
use crate::{
    Contact, EMPLOYMENT, Event, FREQUENCY, History, JOB, NewForm, PERSONAL, Rate, Record, SENSITIVE,
};
use sqlx::{PgConnection, Row};
use std::collections::BTreeMap;

/// The most current Employees a Company has (requirements: companies of up to 200).
pub const LIMIT: i64 = 200;
pub const FULL: &str = "Your company has 200 people, the most HRMS holds. Archive someone who has left to add another.";

/// What S11 needs: the Company's date format, number format and currency, its active
/// Departments and its current Employees who aren't leaving (id, name), who can each be a Manager.
pub async fn form(c: &mut PgConnection) -> sqlx::Result<NewForm> {
    let (date_format, number_format, currency) =
        sqlx::query_as("select date_format, number_format, currency::text from company")
            .fetch_one(&mut *c)
            .await?;
    let departments = sqlx::query_as(
        "select id::text, name from department where archived_at is null order by name",
    )
    .fetch_all(&mut *c)
    .await?;
    let people = sqlx::query_as(
        "select id::text, first_name || ' ' || last_name from employee
         where delete_after is null and end_date is null order by first_name, last_name",
    )
    .fetch_all(c)
    .await?;
    Ok((date_format, number_format, currency, departments, people))
}

/// S11 as the form sends it. Empty strings are unset; dates and the amount are as typed.
pub struct NewEmployee {
    pub first_name: String,
    pub last_name: String,
    pub work_email: String,
    pub job_title: String,
    pub department_id: String,
    pub manager_id: String,
    pub start_date: String,
    pub employment_type: String,
    pub pay: String,
    pub pay_from: String,
}

/// Adds an Employee and, when a salary is given, their first Pay rate (monthly), with a Field
/// history row for every value set, all in the caller's transaction. Returns the new id, or
/// `Err` with nothing written: one line per problem, each a field name, or
/// `taken <id> <who>` when a current Employee has the work email; or `FULL`.
#[expect(
    clippy::expect_used,
    reason = "the start date and pay are validated before the insert, and a new Employee has no rates"
)]
pub async fn add(
    c: &mut PgConnection,
    user: &str,
    n: NewEmployee,
) -> sqlx::Result<Result<String, String>> {
    // the lock makes concurrent adds wait, so they can't both pass the limit or the email check
    let (date_format, number_format, currency): (String, String, String) =
        sqlx::query_as("select date_format, number_format, currency::text from company for update")
            .fetch_one(&mut *c)
            .await?;
    let (first, last, email) = (n.first_name.trim(), n.last_name.trim(), n.work_email.trim());
    let (title, department, manager) = (
        n.job_title.trim(),
        n.department_id.trim(),
        n.manager_id.trim(),
    );
    let (known_department, known_manager): (bool, bool) = sqlx::query_as(
        "select $1 = '' or exists (select from department where id::text = $1 and archived_at is null),
                $2 = '' or exists (select from employee where id::text = $2 and delete_after is null and end_date is null)",
    )
    .bind(department)
    .bind(manager)
    .fetch_one(&mut *c)
    .await?;
    let start = parse_date(&n.start_date, &date_format);
    let pay_from = match n.pay_from.trim() {
        "" => start.clone(),
        typed => parse_date(typed, &date_format),
    };
    let amount = match n.pay.trim() {
        "" => None,
        typed => Some(parse_amount(typed, &currency, &number_format)),
    };
    let name = |s: &str| (1..=200).contains(&s.chars().count());
    let mut problems = Vec::new();
    for (field, ok) in [
        ("first_name", name(first)),
        ("last_name", name(last)),
        ("work_email", valid_email(email)),
        ("job_title", title.chars().count() <= 200),
        ("department_id", known_department),
        ("manager_id", known_manager),
        ("start_date", start.is_some()),
        (
            "employment_type",
            EMPLOYMENT.iter().any(|(t, _)| *t == n.employment_type),
        ),
        ("pay", amount.as_ref().is_none_or(|a| a.is_some())),
        // pay can't start before the job does; left empty, it follows the start date's own error
        (
            "pay_from",
            amount.is_none()
                || start.is_none() && n.pay_from.trim().is_empty()
                || pay_from.is_some() && pay_from >= start,
        ),
    ] {
        if !ok {
            problems.push(field.to_owned());
        }
    }
    if valid_email(email) {
        let holder: Option<(String, String)> = sqlx::query_as(
            "select e.id::text, e.first_name || ' ' || e.last_name || coalesce(' in ' || d.name, '')
             from employee e left join department d on d.id = e.department_id
             where e.work_email = $1::citext and e.delete_after is null",
        )
        .bind(email)
        .fetch_optional(&mut *c)
        .await?;
        if let Some((id, who)) = holder {
            problems.push(format!("taken {id} {who}"));
        }
    }
    if !problems.is_empty() {
        return Ok(Err(problems.join("\n")));
    }
    let current: i64 =
        sqlx::query_scalar("select count(*) from employee where delete_after is null")
            .fetch_one(&mut *c)
            .await?;
    if current >= LIMIT {
        return Ok(Err(FULL.to_owned()));
    }
    let start = start.expect("validated");
    let (id, previous): (String, Option<String>) = sqlx::query_as(
        "insert into employee (company_id, first_name, last_name, work_email, job_title,
                               department_id, manager_id, start_date, employment_type,
                               previous_employee_id)
         select company_id, $2, $3, $4, nullif($5, ''), nullif($6, '')::uuid,
                nullif($7, '')::uuid, $8::date, $9::employment_type,
                -- a Rehire (ADR 0004): their latest archived Employee
                (select p.id from employee p where p.work_email = $4::citext
                 and p.delete_after is not null order by p.end_date desc nulls last limit 1)
         from app_user where id = $1::uuid
         returning id::text, previous_employee_id::text",
    )
    .bind(user)
    .bind(first)
    .bind(last)
    .bind(email)
    .bind(title)
    .bind(department)
    .bind(manager)
    .bind(&start)
    .bind(&n.employment_type)
    .fetch_one(&mut *c)
    .await?;
    let mut rows: Vec<Change> = [
        ("first_name", first),
        ("last_name", last),
        ("work_email", email),
        ("job_title", title),
        ("department_id", department),
        ("manager_id", manager),
        ("start_date", &start),
        ("employment_type", &n.employment_type),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(f, v)| ("employee", id.clone(), f, None, Some(v.to_owned()), false))
    .collect();
    // shortcut: a Field history view must hide this row from all but HR (ADR 0004), when one exists
    rows.extend(previous.map(|p| {
        (
            "employee",
            id.clone(),
            "previous_employee_id",
            None,
            Some(p),
            false,
        )
    }));
    if let Some(Some(amount)) = amount {
        // shortcut: S11 adds a monthly salary only ("per month"); other frequencies are set on S9
        let rate = insert_rate(
            c,
            user,
            &id,
            amount,
            "monthly",
            pay_from.expect("validated"),
        )
        .await?;
        rows.extend(rate.expect("a new Employee has no rates"));
    }
    history(c, user, &id, rows).await?;
    Ok(Ok(id))
}

/// Adds one rate to `employee`'s pay series, by `user`, and returns its Field history rows, or
/// None, writing nothing, when a rate already starts on `from`.
pub(crate) async fn insert_rate(
    c: &mut PgConnection,
    user: &str,
    employee: &str,
    amount: String,
    frequency: &str,
    from: String,
) -> sqlx::Result<Option<Vec<Change<'static>>>> {
    let rate: Option<String> = sqlx::query_scalar(
        "insert into pay_rate (company_id, employee_id, amount, frequency, effective_date, created_by)
         select company_id, $2::uuid, $3::numeric, $4::pay_frequency, $5::date, id
         from app_user where id = $1::uuid
         on conflict (employee_id, effective_date) do nothing
         returning id::text",
    )
    .bind(user)
    .bind(employee)
    .bind(&amount)
    .bind(frequency)
    .bind(&from)
    .fetch_optional(&mut *c)
    .await?;
    Ok(rate.map(|r| {
        vec![
            ("pay_rate", r.clone(), "amount", None, Some(amount), false),
            (
                "pay_rate",
                r.clone(),
                "frequency",
                None,
                Some(frequency.to_owned()),
                false,
            ),
            ("pay_rate", r, "effective_date", None, Some(from), false),
        ]
    }))
}

/// S9 Edit pay (#71): adds a rate, as typed, to a current Employee's pay series, with its Field
/// history, in the caller's transaction. `Err` holds one line per problem, naming the field
/// (`amount`, `frequency`, `effective_date`) and never the typed value, or `taken` when a rate
/// already starts on that date; nothing is written then.
pub async fn add_rate(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    amount: &str,
    frequency: &str,
    from: &str,
) -> sqlx::Result<Result<(), String>> {
    let (date_format, number_format, currency, start): (String, String, String, String) =
        sqlx::query_as(
            "select co.date_format, co.number_format, co.currency::text, e.start_date::text
             from employee e join company co on co.id = e.company_id
             where e.id::text = $1 and e.delete_after is null",
        )
        .bind(id)
        .fetch_one(&mut *c)
        .await?;
    let amount = parse_amount(amount, &currency, &number_format);
    // pay can't start before the job does (ISO dates compare as text)
    let from = parse_date(from, &date_format).filter(|d| *d >= start);
    let problems: Vec<&str> = [
        ("amount", amount.is_some()),
        ("frequency", FREQUENCY.iter().any(|(f, _)| *f == frequency)),
        ("effective_date", from.is_some()),
    ]
    .into_iter()
    .filter_map(|(f, ok)| (!ok).then_some(f))
    .collect();
    let (Some(amount), Some(from), true) = (amount, from, problems.is_empty()) else {
        return Ok(Err(problems.join("\n")));
    };
    let Some(rows) = insert_rate(c, user, id, amount, frequency, from).await? else {
        return Ok(Err("taken".to_owned()));
    };
    history(c, user, id, rows).await?;
    Ok(Ok(()))
}

/// One Field history row: entity, entity id, field, old value, new value, `overwrote_newer`.
pub(crate) type Change<'a> = (
    &'a str,
    String,
    &'a str,
    Option<String>,
    Option<String>,
    bool,
);

/// Writes `rows` to one Employee's Field history as a manual change by `user`, or an import when
/// the transaction set `app.change_source`.
pub(crate) async fn history(
    c: &mut PgConnection,
    user: &str,
    employee: &str,
    rows: Vec<Change<'_>>,
) -> sqlx::Result<()> {
    let (mut entities, mut ids, mut fields) = (Vec::new(), Vec::new(), Vec::new());
    let (mut olds, mut news, mut overwrote) = (Vec::new(), Vec::new(), Vec::new());
    for (e, i, f, mut old, mut new, o) in rows {
        // TRD §4: pay amounts and Bank and ID values never reach `field_change`; the row records
        // only that they changed (the amount itself stays in `pay_rate`).
        if (e == "pay_rate" && f == "amount") || e == "employee_sensitive" {
            (old, new) = (None, None);
        }
        entities.push(e);
        ids.push(i);
        fields.push(f);
        olds.push(old);
        news.push(new);
        overwrote.push(o);
    }
    sqlx::query(
        "insert into field_change (company_id, employee_id, entity, entity_id, field, old_value,
                                   new_value, overwrote_newer, source, changed_by, changed_by_name)
         select u.company_id, $2::uuid, f.entity, f.entity_id::uuid, f.field, f.old, f.new, f.o,
                coalesce(nullif(current_setting('app.change_source', true), ''), 'manual')::change_source, u.id, e.first_name || ' ' || e.last_name
         from app_user u left join employee e on e.id = u.employee_id,
              unnest($3::text[], $4::text[], $5::text[], $6::text[], $7::text[], $8::bool[])
                as f (entity, entity_id, field, old, new, o)
         where u.id = $1::uuid",
    )
    .bind(user)
    .bind(employee)
    .bind(entities)
    .bind(ids)
    .bind(fields)
    .bind(olds)
    .bind(news)
    .bind(overwrote)
    .execute(c)
    .await?;
    Ok(())
}

/// An Employee as stored, with every JOB then PERSONAL field as text ("" when unset).
struct Current {
    /// Once archived: their last day and Purge date, ISO.
    archived: Option<(String, String)>,
    version: i32,
    date_format: String,
    manager_id: Option<String>,
    name: String,
    work_email: String,
    department: Option<String>,
    manager: Option<String>,
    values: Vec<String>,
}

async fn current(c: &mut PgConnection, id: &str) -> sqlx::Result<Option<Current>> {
    // the coalesced columns are JOB then PERSONAL, in their order
    let row = sqlx::query(
        "select e.version, co.date_format, e.manager_id::text, e.first_name || ' ' || e.last_name,
                e.work_email::text, d.name, m.first_name || ' ' || m.last_name,
                coalesce(e.job_title, ''), coalesce(e.department_id::text, ''),
                coalesce(e.manager_id::text, ''), coalesce(e.employment_type::text, ''),
                e.start_date::text,
                e.first_name, e.last_name, coalesce(e.phone, ''),
                coalesce(e.date_of_birth::text, ''), coalesce(e.personal_email::text, ''),
                coalesce(e.address, ''),
                case when e.delete_after is not null or e.end_date < (now() at time zone co.time_zone)::date
                     then array[e.end_date, coalesce(e.delete_after, e.end_date + make_interval(months => co.retention_months))::date]::text[] end
         from employee e
         join company co on co.id = e.company_id
         left join department d on d.id = e.department_id
         left join employee m on m.id = e.manager_id
         where e.id::text = $1",
    )
    .bind(id)
    .fetch_optional(c)
    .await?;
    let Some(r) = row else { return Ok(None) };
    let archived: Option<Vec<Option<String>>> = r.try_get(7 + JOB.len() + PERSONAL.len())?;
    Ok(Some(Current {
        archived: archived.and_then(|d| match d.as_slice() {
            [last, Some(purge)] => Some((last.clone().unwrap_or_default(), purge.clone())),
            _ => None,
        }),
        version: r.try_get(0)?,
        date_format: r.try_get(1)?,
        manager_id: r.try_get(2)?,
        name: r.try_get(3)?,
        work_email: r.try_get(4)?,
        department: r.try_get(5)?,
        manager: r.try_get(6)?,
        values: (7..7 + JOB.len() + PERSONAL.len())
            .map(|i| r.try_get(i))
            .collect::<sqlx::Result<_>>()?,
    }))
}

fn is_date(field: &str) -> bool {
    matches!(field, "start_date" | "date_of_birth")
}

/// An Employee's S9 record and their Manager's id (for `authorize`; no one's once archived), or
/// None when there is no such Employee in this Company. `edit` is left None for the caller to fill.
pub async fn profile(
    c: &mut PgConnection,
    id: &str,
) -> sqlx::Result<Option<(Option<String>, Record)>> {
    let Some(cur) = current(c, id).await? else {
        return Ok(None);
    };
    let fields = JOB
        .iter()
        .chain(&PERSONAL)
        .zip(&cur.values)
        .map(|((field, _), raw)| {
            let shown = match *field {
                _ if raw.is_empty() => None,
                "department_id" => cur.department.clone(),
                "manager_id" => cur.manager.clone(),
                "employment_type" => Some(
                    EMPLOYMENT
                        .iter()
                        .find(|(t, _)| t == raw)
                        .map_or(raw.clone(), |(_, label)| (*label).to_owned()),
                ),
                f if is_date(f) => Some(date(raw, &cur.date_format)),
                _ => Some(raw.clone()),
            };
            ((*field).to_owned(), raw.clone(), shown)
        })
        .collect();
    let archived = cur.archived.map(|(last, purge)| {
        (
            date(&last, &cur.date_format),
            date(&purge, &cur.date_format),
        )
    });
    Ok(Some((
        cur.manager_id.filter(|_| archived.is_none()),
        Record {
            archived,
            name: cur.name,
            work_email: cur.work_email,
            version: cur.version,
            date_format: cur.date_format,
            fields,
            edit: None,
            pay: None,
            previously: None,
            pay_form: None,
            sensitive: None,
            edit_sensitive: false,
            contacts: None,
            documents: None,
            upload: None,
            history: None,
            completeness: None,
            recent: vec![],
            stamps: vec![],
            data_download: false,
            offboard: false,
            last_day: None,
            leave: None,
        },
    )))
}

/// A Rehire's archived Employee, as (id, end date as shown); None once that record is Purged (the
/// foreign key clears the link).
pub async fn previously(c: &mut PgConnection, id: &str) -> sqlx::Result<Option<(String, String)>> {
    let row: Option<(String, String, String)> = sqlx::query_as(
        "select p.id::text, p.end_date::text, co.date_format from employee e
         join employee p on p.id = e.previous_employee_id
         join company co on co.id = e.company_id
         where e.id::text = $1",
    )
    .bind(id)
    .fetch_optional(c)
    .await?;
    Ok(row.map(|(id, end, f)| (id, date(&end, &f))))
}

/// An Employee's pay series as shown, newest first: each rate in the Company's money
/// format and a note saying whether it's in force (the latest one started on or before today
/// in the Company's time zone), still to start, or earlier.
pub async fn pay(c: &mut PgConnection, id: &str) -> sqlx::Result<Vec<Rate>> {
    let rows: Vec<(String, String, String, String, String, String, String)> = sqlx::query_as(
        "select p.amount::text, p.frequency::text, p.effective_date::text,
                case when p.effective_date > t.today then 'later'
                     when p.effective_date = max(p.effective_date)
                          filter (where p.effective_date <= t.today) over () then 'now'
                     else 'before' end,
                co.currency::text, co.number_format, co.date_format
         from pay_rate p
         join company co on co.id = p.company_id
         cross join lateral (select (now() at time zone co.time_zone)::date as today) t
         where p.employee_id::text = $1
         order by p.effective_date desc",
    )
    .bind(id)
    .fetch_all(c)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(amount, frequency, from, when, currency, number_format, date_format)| {
                let per = per(&frequency);
                let from = date(&from, &date_format);
                let note = match when.as_str() {
                    "now" => format!("In force, from {from}"),
                    "later" => format!("Starts {from}"),
                    _ => format!("Earlier, from {from}"),
                };
                (
                    format!("{} {per}", money(&amount, &currency, &number_format)),
                    note,
                )
            },
        )
        .collect())
}

/// A `pay_frequency` as the words after an amount.
pub(crate) fn per(frequency: &str) -> &'static str {
    match frequency {
        "hourly" => "an hour",
        "weekly" => "a week",
        "fortnightly" => "a fortnight",
        "yearly" => "a year",
        _ => "a month",
    }
}

/// Whether a current Employee has any pay on record, without reading it.
pub async fn has_pay(c: &mut PgConnection, id: &str) -> sqlx::Result<bool> {
    sqlx::query_scalar("select exists (select from pay_rate where employee_id::text = $1)")
        .bind(id)
        .fetch_one(c)
        .await
}

/// Reveal (TRD §4): logs that `user` viewed `id`'s pay, in the caller's transaction, then
/// returns it. The caller returns it only once that transaction commits.
pub async fn reveal_pay(
    c: &mut PgConnection,
    user: &str,
    id: &str,
) -> sqlx::Result<Option<Vec<Rate>>> {
    let pay = pay(c, id).await?;
    if pay.is_empty() {
        return Ok(None);
    }
    log_view(c, user, id, "pay").await?;
    Ok(Some(pay))
}

/// Logs that `user` viewed `id`'s `field` (TRD §4); no log row, no value.
pub(crate) async fn log_view(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    field: &str,
) -> sqlx::Result<()> {
    let logged = sqlx::query(
        "insert into sensitive_view (company_id, employee_id, field, viewed_by, viewed_by_name)
         select u.company_id, $2::uuid, $3, u.id,
                coalesce(e.first_name || ' ' || e.last_name, u.email::text)
         from app_user u left join employee e on e.id = u.employee_id
         where u.id = $1::uuid",
    )
    .bind(user)
    .bind(id)
    .bind(field)
    .execute(c)
    .await?
    .rows_affected();
    if logged != 1 {
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(())
}

/// One Employee's Bank and ID as stored, each SENSITIVE field in order ("" when unset).
pub(crate) async fn sensitive_values(c: &mut PgConnection, id: &str) -> sqlx::Result<Vec<String>> {
    let row: Option<sqlx::types::Json<BTreeMap<String, Option<String>>>> = sqlx::query_scalar(
        "select to_jsonb(s) from employee_sensitive s where employee_id::text = $1",
    )
    .bind(id)
    .fetch_optional(c)
    .await?;
    let row = row.map(|r| r.0).unwrap_or_default();
    Ok(SENSITIVE
        .iter()
        .map(|(f, _)| row.get(*f).cloned().flatten().unwrap_or_default())
        .collect())
}

/// S9 Bank and ID, masked (TRD §4): each SENSITIVE field as (field, None when unset).
pub async fn sensitive(
    c: &mut PgConnection,
    id: &str,
) -> sqlx::Result<Vec<(String, Option<String>)>> {
    let values = sensitive_values(c, id).await?;
    Ok(SENSITIVE
        .iter()
        .zip(values)
        .map(|((f, _), v)| ((*f).to_owned(), (!v.is_empty()).then(|| mask(f, &v))))
        .collect())
}

/// A SENSITIVE value as masked (TRD §4). Long numbers keep their last 4 characters, like
/// `•••• 4412`; names and short codes show none.
pub(crate) fn mask(field: &str, v: &str) -> String {
    let tail = matches!(field, "bank_account_number" | "national_id" | "tax_id");
    let chars: Vec<char> = v.chars().collect();
    // 4 of fewer than 8 characters would give most of it away
    if tail && chars.len() >= 8 {
        format!(
            "•••• {}",
            chars[chars.len() - 4..].iter().collect::<String>()
        )
    } else {
        "••••".to_owned()
    }
}

/// Stores one Employee's Bank and ID: `new` holds each SENSITIVE field in order, "" for unset.
/// Shared by S9's edit and an approved Proposed change (#111).
pub(crate) async fn put_sensitive(
    c: &mut PgConnection,
    id: &str,
    new: &[String],
) -> sqlx::Result<()> {
    sqlx::query(
        "insert into employee_sensitive (employee_id, company_id, bank_account_name, bank_name,
                bank_account_number, bank_routing_code, national_id, tax_id)
         select id, company_id, nullif($2, ''), nullif($3, ''), nullif($4, ''), nullif($5, ''),
                nullif($6, ''), nullif($7, '')
         from employee where id::text = $1
         on conflict (employee_id) do update set bank_account_name = excluded.bank_account_name,
                bank_name = excluded.bank_name, bank_account_number = excluded.bank_account_number,
                bank_routing_code = excluded.bank_routing_code,
                national_id = excluded.national_id, tax_id = excluded.tax_id",
    )
    .bind(id)
    .bind(&new[0])
    .bind(&new[1])
    .bind(&new[2])
    .bind(&new[3])
    .bind(&new[4])
    .bind(&new[5])
    .execute(c)
    .await
    .map(|_| ())
}

/// Reveal (TRD §4): logs that `user` viewed one of `id`'s SENSITIVE fields, in the caller's
/// transaction, then returns it; None, logging nothing, when it's unset or not one of them.
pub async fn reveal_sensitive(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    field: &str,
) -> sqlx::Result<Option<String>> {
    let Some(i) = SENSITIVE.iter().position(|(f, _)| *f == field) else {
        return Ok(None);
    };
    let value = sensitive_values(c, id).await?.swap_remove(i);
    if value.is_empty() {
        return Ok(None);
    }
    log_view(c, user, id, field).await?;
    Ok(Some(value))
}

/// S9 Edit bank and ID (#72): saves a current Employee's SENSITIVE fields as typed, where a
/// blank keeps the stored value, with a Field history row each and a bumped `version`, in
/// the caller's transaction. A save that changes nothing writes nothing.
pub async fn save_sensitive(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    values: &BTreeMap<String, String>,
) -> sqlx::Result<Result<(), String>> {
    let found: Option<String> = sqlx::query_scalar(
        "select company_id::text from employee where id::text = $1 and delete_after is null for update",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await?;
    if found.is_none() {
        return Ok(Err(crate::NO_ONE.to_owned()));
    }
    let old = sensitive_values(c, id).await?;
    let new: Vec<String> = SENSITIVE
        .iter()
        .zip(&old)
        .map(
            |((f, _), o)| match values.get(*f).map_or("", |v| v.trim()) {
                "" => o.clone(),
                typed => typed.to_owned(),
            },
        )
        .collect();
    if new == old {
        return Ok(Ok(()));
    }
    put_sensitive(c, id, &new).await?;
    sqlx::query("update employee set version = version + 1 where id::text = $1")
        .bind(id)
        .execute(&mut *c)
        .await?;
    let some = |v: &str| (!v.is_empty()).then(|| v.to_owned());
    // shortcut: these rows hold Bank and ID values in plain text, like employee_sensitive; encrypt both together
    let rows = SENSITIVE
        .iter()
        .enumerate()
        .filter(|&(i, _)| new[i] != old[i])
        .map(|(i, (f, _))| {
            (
                "employee_sensitive",
                id.to_owned(),
                *f,
                some(&old[i]),
                some(&new[i]),
                false,
            )
        })
        .collect();
    history(c, user, id, rows).await.map(Ok)
}

/// S9's Emergency contacts (#72), in their order: (id, name, relationship, phone).
pub async fn contacts(c: &mut PgConnection, id: &str) -> sqlx::Result<Vec<Contact>> {
    sqlx::query_as(
        "select id::text, name, coalesce(relationship, ''), phone from emergency_contact
         where employee_id::text = $1 order by sort_order, id",
    )
    .bind(id)
    .fetch_all(c)
    .await
}

const CONTACT: [&str; 3] = ["name", "relationship", "phone"];

/// Locks a current Employee so their contact changes run one at a time; false when there's none.
pub(crate) async fn lock(c: &mut PgConnection, id: &str) -> sqlx::Result<bool> {
    sqlx::query("select from employee where id::text = $1 and delete_after is null for update")
        .bind(id)
        .fetch_optional(c)
        .await
        .map(|r| r.is_some())
}

/// Writes a Field history row for each contact field that changed and bumps the Employee's
/// version, or nothing when nothing changed.
async fn contact_changed(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    rows: Vec<Change<'_>>,
) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query("update employee set version = version + 1 where id::text = $1")
        .bind(id)
        .execute(&mut *c)
        .await?;
    history(c, user, id, rows).await
}

fn contact_rows<'a>(cid: &str, old: [&str; 3], new: [&str; 3]) -> Vec<Change<'a>> {
    let some = |v: &str| (!v.is_empty()).then(|| v.to_owned());
    CONTACT
        .iter()
        .zip(old.into_iter().zip(new))
        .filter(|(_, (o, n))| o != n)
        .map(|(f, (o, n))| {
            (
                "emergency_contact",
                cid.to_owned(),
                *f,
                some(o),
                some(n),
                false,
            )
        })
        .collect()
}

/// Adds an Emergency contact last (`contact` empty) or edits one, as typed: name, relationship,
/// phone. A refusal names the field.
pub async fn save_contact(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    contact: &str,
    typed: [&str; 3],
) -> sqlx::Result<Result<(), String>> {
    let new = typed.map(str::trim);
    let [name, relationship, phone] = new;
    let chars = |s: &str| s.chars().count();
    if !(1..=200).contains(&chars(name)) {
        return Ok(Err("Enter their name, up to 200 characters.".to_owned()));
    }
    if chars(relationship) > 100 {
        return Ok(Err("Keep the relationship to 100 characters.".to_owned()));
    }
    if !(1..=50).contains(&chars(phone)) {
        return Ok(Err(
            "Enter their phone number, up to 50 characters.".to_owned()
        ));
    }
    if !lock(c, id).await? {
        return Ok(Err(crate::NO_ONE.to_owned()));
    }
    if contact.is_empty() {
        // the same contact sent twice (a double click before the page hydrates) is added once
        let twice: bool = sqlx::query_scalar(
            "select exists (select from emergency_contact where employee_id::text = $1
                and name = $2 and coalesce(relationship, '') = $3 and phone = $4)",
        )
        .bind(id)
        .bind(name)
        .bind(relationship)
        .bind(phone)
        .fetch_one(&mut *c)
        .await?;
        if twice {
            return Ok(Ok(()));
        }
        let cid: String = sqlx::query_scalar(
            "insert into emergency_contact (company_id, employee_id, name, relationship, phone, sort_order)
             select company_id, id, $2, nullif($3, ''), $4,
                    coalesce((select max(sort_order) + 1 from emergency_contact where employee_id = e.id), 0)
             from employee e where id::text = $1
             returning id::text",
        )
        .bind(id)
        .bind(name)
        .bind(relationship)
        .bind(phone)
        .fetch_one(&mut *c)
        .await?;
        let rows = contact_rows(&cid, ["", "", ""], new);
        return contact_changed(c, user, id, rows).await.map(Ok);
    }
    let old: Option<(String, String, String)> = sqlx::query_as(
        "select name, coalesce(relationship, ''), phone from emergency_contact
         where id::text = $1 and employee_id::text = $2",
    )
    .bind(contact)
    .bind(id)
    .fetch_optional(&mut *c)
    .await?;
    let Some((o_name, o_rel, o_phone)) = old else {
        return Ok(Err(GONE.to_owned()));
    };
    sqlx::query(
        "update emergency_contact set name = $2, relationship = nullif($3, ''), phone = $4
         where id::text = $1",
    )
    .bind(contact)
    .bind(name)
    .bind(relationship)
    .bind(phone)
    .execute(&mut *c)
    .await?;
    let rows = contact_rows(contact, [&o_name, &o_rel, &o_phone], new);
    contact_changed(c, user, id, rows).await.map(Ok)
}

const GONE: &str = "That contact was removed. Reload to see the current list.";

/// Removes an Emergency contact, or moves it "up" or "down" one place from `from`, where the
/// page showed it. Moving renumbers the list 0.. so contacts that share a sort order still move.
pub async fn change_contact(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    contact: &str,
    change: &str,
    from: Option<usize>,
) -> sqlx::Result<Result<(), String>> {
    if !lock(c, id).await? {
        return Ok(Err(crate::NO_ONE.to_owned()));
    }
    let list: Vec<(String, i16)> = sqlx::query_as(
        "select id::text, sort_order from emergency_contact where employee_id::text = $1
         order by sort_order, id",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    let Some(at) = list.iter().position(|(i, _)| i == contact) else {
        return Ok(Err(GONE.to_owned()));
    };
    // a second Move (a double click before the page hydrates) finds it moved already
    if change != "remove" && from.is_some_and(|f| f != at) {
        return Ok(Ok(()));
    }
    let to = match change {
        "remove" => {
            let (name, rel, phone): (String, String, String) = sqlx::query_as(
                "delete from emergency_contact where id::text = $1
                 returning name, coalesce(relationship, ''), phone",
            )
            .bind(contact)
            .fetch_one(&mut *c)
            .await?;
            let rows = contact_rows(contact, [&name, &rel, &phone], ["", "", ""]);
            return contact_changed(c, user, id, rows).await.map(Ok);
        }
        "up" => at.checked_sub(1),
        "down" => Some(at + 1).filter(|&t| t < list.len()),
        _ => return Ok(Err("change".to_owned())),
    };
    // already first or last: nothing to do
    let Some(to) = to else { return Ok(Ok(())) };
    let mut order: Vec<&(String, i16)> = list.iter().collect();
    order.swap(at, to);
    let moved: Vec<(usize, &(String, i16))> = order
        .into_iter()
        .enumerate()
        .filter(|(n, (_, was))| *n as i16 != *was)
        .collect();
    let ids: Vec<&str> = moved.iter().map(|(_, (i, _))| i.as_str()).collect();
    let places: Vec<i16> = moved.iter().map(|(n, _)| *n as i16).collect();
    sqlx::query(
        "update emergency_contact set sort_order = f.n
         from unnest($1::text[], $2::int2[]) as f (id, n) where emergency_contact.id::text = f.id",
    )
    .bind(&ids)
    .bind(&places)
    .execute(&mut *c)
    .await?;
    let rows = moved
        .iter()
        .map(|(n, (i, was))| {
            let (was, n) = (was.to_string(), n.to_string());
            (
                "emergency_contact",
                i.clone(),
                "sort_order",
                Some(was),
                Some(n),
                false,
            )
        })
        .collect();
    contact_changed(c, user, id, rows).await.map(Ok)
}

/// Saves one S9 section, "job" or "personal", of a current Employee: `values` as typed, and
/// `opened` as stored when the form opened at `version`. Writes the fields that changed, a
/// Field history row for each and a bumped `version`, in the caller's transaction; a save that
/// changes nothing writes nothing. `Err` comes back with nothing written: one field name per
/// line; or, when someone else changed a field since the form opened and `force` is false,
/// `conflict <who>` then `<field> <their value>` per field. With `force`, those fields'
/// history rows are marked `overwrote_newer`.
#[expect(clippy::too_many_arguments, reason = "one per part of the form")]
pub async fn save(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    section: &str,
    version: i32,
    values: &BTreeMap<String, String>,
    opened: &BTreeMap<String, String>,
    force: bool,
) -> sqlx::Result<Result<(), String>> {
    let (fields, offset): (&[(&str, &str)], usize) = match section {
        "job" => (&JOB, 0),
        "personal" => (&PERSONAL, JOB.len()),
        _ => return Ok(Err("section".to_owned())),
    };
    // concurrent saves of one Employee wait, so each compares against what the last one wrote
    sqlx::query("select from employee where id::text = $1 for update")
        .bind(id)
        .execute(&mut *c)
        .await?;
    let Some(cur) = current(c, id).await?.filter(|e| e.archived.is_none()) else {
        return Ok(Err(crate::NO_ONE.to_owned()));
    };
    let mut new = cur.values.clone();
    let mut problems = Vec::new();
    for (i, (field, _)) in fields.iter().enumerate() {
        let typed = values.get(*field).map_or("", |v| v.trim());
        match (is_date(field) && !typed.is_empty()).then(|| parse_date(typed, &cur.date_format)) {
            Some(None) => problems.push(*field),
            Some(Some(iso)) => new[offset + i] = iso,
            None => new[offset + i] = typed.to_owned(),
        }
    }
    let (known_department, known_manager, fits_start): (bool, bool, bool) = sqlx::query_as(
        "select $2 = '' or exists (select from department where id::text = $2 and archived_at is null),
                $3 = '' or $3 <> $1 and exists (select from employee where id::text = $3 and delete_after is null and end_date is null),
                coalesce((select end_date is null or end_date >= nullif($4, '')::date
                          from employee where id::text = $1), false)
                and not exists (select from pay_rate where employee_id::text = $1
                                and effective_date < nullif($4, '')::date)",
    )
    .bind(id)
    .bind(&new[1])
    .bind(&new[2])
    .bind(&new[4])
    .fetch_one(&mut *c)
    .await?;
    let chars = |v: &str| v.chars().count();
    // shortcut: a Manager chain may loop (A manages B manages A); check for cycles when the org chart needs it
    for (i, (field, _)) in fields.iter().enumerate() {
        let v = new[offset + i].as_str();
        let ok = v == cur.values[offset + i]
            || match *field {
                "first_name" | "last_name" => (1..=200).contains(&chars(v)),
                "job_title" => chars(v) <= 200,
                "department_id" => known_department,
                "manager_id" => known_manager,
                "employment_type" => EMPLOYMENT.iter().any(|(t, _)| *t == v),
                "start_date" => fits_start,
                "personal_email" => v.is_empty() || valid_email(v),
                "phone" => chars(v) <= 50,
                "address" => chars(v) <= 500,
                _ => true,
            };
        if !ok && !problems.contains(field) {
            problems.push(field);
        }
    }
    if !problems.is_empty() {
        return Ok(Err(problems.join("\n")));
    }
    // someone else's value, still there, that this save would replace
    let conflicts: Vec<usize> = (offset..offset + fields.len())
        .filter(|&i| {
            let was = opened.get(fields[i - offset].0).map_or("", |v| v.as_str());
            version != cur.version && cur.values[i] != was && new[i] != cur.values[i]
        })
        .collect();
    if !conflicts.is_empty() && !force {
        let names: Vec<&str> = conflicts.iter().map(|&i| fields[i - offset].0).collect();
        let who: Option<Option<String>> = sqlx::query_scalar(
            "select changed_by_name from field_change
             where employee_id::text = $1 and entity = 'employee' and field = any($2)
             order by id desc limit 1",
        )
        .bind(id)
        .bind(&names)
        .fetch_optional(&mut *c)
        .await?;
        let mut lines = vec![format!(
            "conflict {}",
            who.flatten().unwrap_or_else(|| "Someone".to_owned())
        )];
        lines.extend(
            conflicts
                .iter()
                .map(|&i| format!("{} {}", fields[i - offset].0, cur.values[i])),
        );
        return Ok(Err(lines.join("\n")));
    }
    let changed: Vec<usize> = (offset..offset + fields.len())
        .filter(|&i| new[i] != cur.values[i])
        .collect();
    if changed.is_empty() {
        return Ok(Ok(()));
    }
    sqlx::query(
        "update employee set job_title = nullif($2, ''), department_id = nullif($3, '')::uuid,
                manager_id = nullif($4, '')::uuid,
                employment_type = nullif($5, '')::employment_type, start_date = $6::date,
                first_name = $7, last_name = $8, phone = nullif($9, ''),
                date_of_birth = nullif($10, '')::date, personal_email = nullif($11, '')::citext,
                address = nullif($12, ''), version = version + 1
         where id::text = $1",
    )
    .bind(id)
    .bind(&new[0])
    .bind(&new[1])
    .bind(&new[2])
    .bind(&new[3])
    .bind(&new[4])
    .bind(&new[5])
    .bind(&new[6])
    .bind(&new[7])
    .bind(&new[8])
    .bind(&new[9])
    .bind(&new[10])
    .execute(&mut *c)
    .await?;
    let some = |v: &str| (!v.is_empty()).then(|| v.to_owned());
    let rows = changed
        .iter()
        .map(|&i| {
            let field = fields[i - offset].0;
            (
                "employee",
                id.to_owned(),
                field,
                some(&cur.values[i]),
                some(&new[i]),
                conflicts.contains(&i),
            )
        })
        .collect();
    history(c, user, id, rows).await.map(Ok)
}

/// Which S9 section a change belongs to, and what to call the field.
fn describe(entity: &str, field: &str) -> (&'static str, String) {
    let label = |list: &[(&str, &str)]| {
        list.iter()
            .find(|(f, _)| *f == field)
            .map(|(_, l)| (*l).to_owned())
    };
    let plain = || field.replace('_', " ");
    match entity {
        "employee" => match (label(&JOB), label(&PERSONAL)) {
            (Some(l), _) => ("Job", l),
            (_, Some(l)) => ("Personal", l),
            _ if field == "delete_after" => ("Job", "Deletion date".to_owned()),
            _ => ("Job", plain()),
        },
        "pay_rate" => ("Pay", format!("Pay {}", plain())),
        "employee_sensitive" => ("Bank and ID", label(&SENSITIVE).unwrap_or_else(plain)),
        "emergency_contact" => ("Emergency", format!("Contact {}", plain())),
        "leave_request" => ("Leave", format!("Leave {}", plain().replace("leave ", ""))),
        // the field arrives as "<Leave type> allowance <year>" (history_of names the type)
        "leave_allowance" => ("Leave", plain()),
        _ => ("Documents", format!("Document {}", plain())),
    }
}

/// S10: one Employee's Field history, newest first, up to 200 changes. What the viewer may not
/// see is left out: pay and Bank and ID rows without `sensitive`, Documents without `documents`,
/// and the Rehire link and the reason someone left without `hr`. Pay amounts and Bank and ID values are never returned, so
/// they can't reach the first render (TRD §4).
pub async fn history_of(
    c: &mut PgConnection,
    id: &str,
    sensitive: bool,
    documents: bool,
    hr: bool,
) -> sqlx::Result<History> {
    let (created, f, nf): (String, String, String) = sqlx::query_as(
        "select (e.created_at at time zone co.time_zone)::date::text, co.date_format, co.number_format
         from employee e join company co on co.id = e.company_id where e.id::text = $1",
    )
    .bind(id)
    .fetch_one(&mut *c)
    .await?;
    type Row = (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        bool,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select fc.entity,
                case when fc.entity = 'leave_allowance'
                          then (select t.name from leave_type t where t.id = fc.entity_id) || ' ' || fc.field
                     else fc.field end,
                case when fc.entity = 'employee' and fc.field = 'department_id'
                          then (select x.name from department x where x.id::text = fc.old_value)
                     when fc.entity = 'employee' and fc.field = 'manager_id'
                          then (select x.first_name || ' ' || x.last_name from employee x where x.id::text = fc.old_value)
                     else fc.old_value end,
                case when fc.entity = 'employee' and fc.field = 'department_id'
                          then (select x.name from department x where x.id::text = fc.new_value)
                     when fc.entity = 'employee' and fc.field = 'manager_id'
                          then (select x.first_name || ' ' || x.last_name from employee x where x.id::text = fc.new_value)
                     else fc.new_value end,
                fc.changed_by_name, fc.approved_by_name, fc.source::text, fc.overwrote_newer,
                (fc.changed_at at time zone co.time_zone)::date::text
         from field_change fc join company co on co.id = fc.company_id
         where fc.employee_id::text = $1
           and fc.entity not in ('change_request', 'change_request_item', 'app_user', 'ask') -- shortcut: a password change shows only in the owner's export, give it a label to show it here
           and ($2 or fc.entity not in ('pay_rate', 'employee_sensitive'))
           and ($3 or fc.entity <> 'document')
           and ($2 or not exists (select 1 from document d join document_kind k on k.id = d.kind_id
                                  where fc.entity = 'document' and d.id = fc.entity_id and k.sensitive))
           and ($4 or fc.field not in ('previous_employee_id', 'offboard_reason'))
         order by fc.changed_at desc, fc.id desc
         limit 200",
    )
    .bind(id)
    .bind(sensitive)
    .bind(documents)
    .bind(hr)
    .fetch_all(c)
    .await?;
    let events = rows
        .into_iter()
        .map(
            |(entity, field, old, new, by, approved_by, source, overwrote_newer, on)| {
                let (section, label) = describe(&entity, &field);
                let masked =
                    (entity == "pay_rate" && field == "amount") || entity == "employee_sensitive";
                let dated = [
                    "start_date",
                    "end_date",
                    "delete_after",
                    "date_of_birth",
                    "effective_date",
                    "expires_on",
                ]
                .contains(&field.as_str());
                let counted = match entity.as_str() {
                    "leave_request" => ["days", "unpaid_days"].contains(&field.as_str()),
                    "leave_allowance" => !field.contains("adjustment_reason"),
                    _ => false,
                };
                let show = |v: Option<String>| {
                    if masked {
                        None
                    } else {
                        v.map(|v| match v.parse::<f64>() {
                            Ok(n) if counted => crate::leave::days(n, &nf),
                            _ if dated => date(&v, &f),
                            _ => v,
                        })
                    }
                };
                Event {
                    section: section.to_owned(),
                    field: label,
                    old: show(old),
                    new: show(new),
                    masked,
                    by: by.unwrap_or_else(|| "Someone".to_owned()),
                    approved_by,
                    source,
                    overwrote_newer,
                    on: date(&on, &f),
                }
            },
        )
        .collect();
    Ok(History {
        created: date(&created, &f),
        events,
    })
}

/// Completeness (GLOSSARY): the names of the items missing from employee `e`, joined to
/// `employee_sensitive` as `s`. The one definition, for the S8 directory and the S9 meter.
// shortcut: Documents aren't counted, `document_kind` has no required flag; add when it does
const MISSING: &str = "array_remove(array[
    case when coalesce(e.job_title, '') = '' then 'Job title' end,
    case when e.department_id is null then 'Department' end,
    case when e.employment_type is null then 'Employment type' end,
    case when coalesce(e.phone, '') = '' then 'Phone' end,
    case when coalesce(e.address, '') = '' then 'Address' end,
    case when e.date_of_birth is null then 'Date of birth' end,
    case when not exists (select from pay_rate x where x.employee_id = e.id) then 'Pay' end,
    case when coalesce(s.bank_account_number, '') = '' then 'Bank account' end,
    case when coalesce(s.national_id, '') = '' then 'National ID' end,
    case when coalesce(s.tax_id, '') = '' then 'Tax ID' end,
    case when not exists (select from emergency_contact x where x.employee_id = e.id) then 'Emergency contact' end
], null)";

/// What an Employee is missing (None once archived), for `ViewCompleteness`.
pub async fn missing(c: &mut PgConnection, id: &str) -> sqlx::Result<Option<Vec<String>>> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "select {MISSING} from employee e
         join company co on co.id = e.company_id
         left join employee_sensitive s on s.employee_id = e.id
         where e.id::text = $1 and (e.end_date is null or e.end_date >= (now() at time zone co.time_zone)::date)"
    )))
    .bind(id)
    .fetch_optional(c)
    .await
}

/// The JOB and PERSONAL fields changed in the last 7 days, for the S9 dot.
pub async fn recent(c: &mut PgConnection, id: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        // `add` writes its rows in the transaction that sets `created_at`, so they're not changes
        "select distinct fc.field from field_change fc join employee e on e.id = fc.employee_id
         where e.id::text = $1 and fc.entity = 'employee' and fc.changed_at > e.created_at
           and fc.changed_at > now() - interval '7 days'",
    )
    .bind(id)
    .fetch_all(c)
    .await
}

/// S9's "last updated by" stamps (#128): the newest change since they were added to each
/// section, as (section, "Updated 18 Nov by Jordan Lee"). Sections are `job` and `personal`
/// (their fields), `pay` and `bank`; the caller drops those the viewer doesn't see.
pub async fn stamps(c: &mut PgConnection, id: &str) -> sqlx::Result<Vec<(String, String)>> {
    let job: Vec<&str> = crate::JOB.iter().map(|(f, _)| *f).collect();
    let personal: Vec<&str> = crate::PERSONAL.iter().map(|(f, _)| *f).collect();
    let rows: Vec<(String, String, bool, String, Option<String>)> = sqlx::query_as(
        // `add` writes its rows in the transaction that sets `created_at`, so they're not changes
        "select distinct on (s) s, d, this_year, date_format, who from (
             select case when fc.entity = 'pay_rate' then 'pay'
                         when fc.entity = 'employee_sensitive' then 'bank'
                         when fc.entity = 'employee' and fc.field = any($2) then 'job'
                         when fc.entity = 'employee' and fc.field = any($3) then 'personal' end as s,
                    (fc.changed_at at time zone co.time_zone)::date::text as d,
                    extract(year from fc.changed_at at time zone co.time_zone)
                      = extract(year from now() at time zone co.time_zone) as this_year,
                    co.date_format, coalesce(fc.approved_by_name, fc.changed_by_name) as who,
                    fc.changed_at, fc.id
             from field_change fc join employee e on e.id = fc.employee_id
                  join company co on co.id = fc.company_id
             where e.id::text = $1 and fc.changed_at > e.created_at
         ) x where s is not null
         order by s, changed_at desc, id desc",
    )
    .bind(id)
    .bind(job)
    .bind(personal)
    .fetch_all(c)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(s, d, this_year, f, who)| {
            let day = if this_year {
                crate::format::day_month(&d, &f)
            } else {
                crate::format::date(&d, &f)
            };
            let by = who.map(|w| format!(" by {w}")).unwrap_or_default();
            (s, format!("Updated {day}{by}"))
        })
        .collect())
}

/// S8: every Employee in the Company with their Employment status, read from their dates
/// in the Company's time zone (TRD §9), in one query (§13), incomplete first then by name.
/// Not `hr`: only the Direct reports of `manager` (the same relation `authorize` reads), and
/// never "incomplete", since what is missing would name Pay and Bank & ID.
pub async fn directory(
    c: &mut PgConnection,
    hr: bool,
    manager: &str,
) -> sqlx::Result<Vec<crate::Person>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        // MISSING is a constant
        "select e.id::text, e.first_name || ' ' || e.last_name, e.work_email::text, e.job_title,
                d.name, m.first_name || ' ' || m.last_name, t.status,
                $1 and t.status <> 'archived' and cardinality({MISSING}) > 0 as incomplete
         from employee e
         join company co on co.id = e.company_id
         cross join lateral (select (now() at time zone co.time_zone)::date as today) d0
         cross join lateral (select case when e.end_date < d0.today then 'archived'
                                         when e.end_date is not null then 'leaving'
                                         when e.start_date > d0.today then 'upcoming'
                                         else 'employed' end as status) t
         left join employee_sensitive s on s.employee_id = e.id
         left join department d on d.id = e.department_id
         left join employee m on m.id = e.manager_id
         where $1 or e.manager_id::text = $2
         order by incomplete desc, e.first_name, e.last_name"
    )))
    .bind(hr)
    .bind(manager)
    .fetch_all(c)
    .await
}
