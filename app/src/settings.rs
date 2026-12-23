//! Company settings (S4, S19): the Company's name, formats and retention, its Leave types,
//! Holidays, Departments and Document kinds.
//! Server only.

use crate::format::{CURRENCIES, DATE_FORMATS, NUMBER_FORMATS, parse_date};
use crate::{
    Change, Company, HolidayRow, LeaveType, LeaveTypeRow, ListRow, Named, Reveals, holidays_opened,
};
use sqlx::PgConnection;

/// How long a closed Company is kept, as P2 promises (TRD §9).
const CLOSED_DAYS: i32 = 30;

/// The Company, the Time zones to choose from (every region/city name Postgres knows), and the
/// ISO day it would be deleted if its account were closed today.
pub async fn company(c: &mut PgConnection) -> sqlx::Result<(Company, Vec<String>, String)> {
    let company = sqlx::query_as(
        "select name, currency::text, date_format, number_format, retention_months, time_zone
         from company",
    )
    .fetch_one(&mut *c)
    .await?;
    let zones = sqlx::query_scalar(
        "select name from pg_timezone_names
         where name ~ '^[A-Z][a-z]+/' and name !~ '^(Etc|SystemV)/' order by name",
    )
    .fetch_all(&mut *c)
    .await?;
    let deleted_on =
        sqlx::query_scalar("select ((now() at time zone time_zone)::date + $1)::text from company")
            .bind(CLOSED_DAYS)
            .fetch_one(c)
            .await?;
    Ok((company, zones, deleted_on))
}

/// An HR admin closes the Company's account (`ManageSettings`), typing its name to confirm: sets
/// the day it's deleted, disables every User and ends every session, with a Field history row.
/// Ok(Err) says why not, and writes nothing.
pub async fn close(
    c: &mut PgConnection,
    user: &str,
    typed: &str,
) -> sqlx::Result<Result<(), &'static str>> {
    use crate::authorize::{Action, Target, actor, authorize};
    let me = actor(c, user).await?;
    if authorize(&me, Action::ManageSettings, &Target::Company).is_err() {
        return Ok(Err(crate::DENIED));
    }
    let closed: Option<String> = sqlx::query_scalar(
        "update company set delete_on = (now() at time zone time_zone)::date + $1
         where name = $2 and delete_on is null returning delete_on::text",
    )
    .bind(CLOSED_DAYS)
    .bind(typed.trim())
    .fetch_optional(&mut *c)
    .await?;
    if closed.is_none() {
        return Ok(Err(
            "That doesn't match. Type the name exactly as it's shown.",
        ));
    }
    record(c, user, "company", None, &["delete_on"], &[None], &[closed]).await?;
    // RLS limits both to this Company
    sqlx::query("delete from session").execute(&mut *c).await?;
    sqlx::query("update app_user set disabled_at = now() where disabled_at is null")
        .execute(c)
        .await?;
    Ok(Ok(()))
}

/// Deletes this Company and all its rows once its day has come in its time zone; false when it
/// isn't due. Irreversible.
pub async fn delete_closed(c: &mut PgConnection) -> sqlx::Result<bool> {
    let due: Option<i32> = sqlx::query_scalar(
        "select 1 from company where id = current_setting('app.company_id')::uuid
           and delete_on <= (now() at time zone time_zone)::date for update",
    )
    .fetch_optional(&mut *c)
    .await?;
    if due.is_none() {
        return Ok(false);
    }
    for sql in [
        // lets the append-only history go, for this transaction only
        "set local app.purge = 'on'",
        // Company-level history has no Employee, so the delete doesn't cascade to it
        "delete from field_change where company_id = current_setting('app.company_id')::uuid",
        "delete from company where id = current_setting('app.company_id')::uuid",
    ] {
        sqlx::query(sql).execute(&mut *c).await?;
    }
    Ok(true)
}

/// Saves the Company step, with one Field history row per changed field in the same
/// transaction. A save that changes nothing writes one `confirmed` row, so the step counts
/// as done (#41). `Ok(Err(field))` names the first field that didn't validate; nothing is
/// written then.
pub async fn save_company(
    c: &mut PgConnection,
    user: &str,
    new: Company,
) -> sqlx::Result<Result<(), &'static str>> {
    let (name, currency, date_format, number_format, retention, time_zone) = &new;
    let known_zone: bool =
        sqlx::query_scalar("select exists (select from pg_timezone_names where name = $1)")
            .bind(time_zone)
            .fetch_one(&mut *c)
            .await?;
    let invalid = if name.trim().is_empty() {
        Some("name")
    } else if !CURRENCIES.iter().any(|(code, _)| code == currency) {
        Some("currency")
    } else if !DATE_FORMATS.iter().any(|(f, _)| f == date_format) {
        Some("date_format")
    } else if !NUMBER_FORMATS.iter().any(|(f, ..)| f == number_format) {
        Some("number_format")
    } else if !(0..=600).contains(retention) {
        Some("retention_months")
    } else if !known_zone {
        Some("time_zone")
    } else {
        None
    };
    if let Some(field) = invalid {
        return Ok(Err(field));
    }
    // locked, so two saves at once can't both diff against the same old values
    let old: Company = sqlx::query_as(
        "select name, currency::text, date_format, number_format, retention_months, time_zone
         from company for update",
    )
    .fetch_one(&mut *c)
    .await?;
    let name = name.trim();
    let pairs = [
        ("name", old.0.as_str(), name.to_string()),
        ("currency", &old.1, currency.clone()),
        ("date_format", &old.2, date_format.clone()),
        ("number_format", &old.3, number_format.clone()),
        (
            "retention_months",
            &old.4.to_string(),
            retention.to_string(),
        ),
        ("time_zone", &old.5, time_zone.clone()),
    ];
    let (mut fields, mut olds, mut news) = (vec![], vec![], vec![]);
    for (field, was, now) in &pairs {
        if *was != now {
            fields.push(*field);
            olds.push(Some(was.to_string()));
            news.push(Some(now.clone()));
        }
    }
    if fields.is_empty() {
        fields.push("confirmed");
        olds.push(None);
        news.push(None);
    }
    sqlx::query(
        "update company set name = $1, currency = $2, date_format = $3, number_format = $4,
                            retention_months = $5, time_zone = $6",
    )
    .bind(name)
    .bind(currency)
    .bind(date_format)
    .bind(number_format)
    .bind(retention)
    .bind(time_zone)
    .execute(&mut *c)
    .await?;
    record(c, user, "company", None, &fields, &olds, &news).await?;
    Ok(Ok(()))
}

/// Writes one Field history row per field, by `user`, for a Company-level `entity`
/// (`entity_id` None = the Company itself).
pub(crate) async fn record(
    c: &mut PgConnection,
    user: &str,
    entity: &str,
    entity_id: Option<&str>,
    fields: &[&str],
    olds: &[Option<String>],
    news: &[Option<String>],
) -> sqlx::Result<()> {
    sqlx::query(
        "insert into field_change (company_id, entity, entity_id, field, old_value, new_value,
                                   source, changed_by, changed_by_name)
         select u.company_id, $5, coalesce($6::uuid, u.company_id), f.field, f.old, f.new,
                'manual', u.id, e.first_name || ' ' || e.last_name
         from app_user u left join employee e on e.id = u.employee_id,
              unnest($2::text[], $3::text[], $4::text[]) as f (field, old, new)
         where u.id = $1::uuid",
    )
    .bind(user)
    .bind(fields)
    .bind(olds)
    .bind(news)
    .bind(entity)
    .bind(entity_id)
    .execute(c)
    .await?;
    Ok(())
}

/// What S3 shows: the Company's name, currency, date format and retention, who last saved the
/// Company step ("You" or their name) and on which day, and whether a Leave type and a Holiday
/// this year exist. Worked out on every load; nothing is stored (#36).
pub type Setup = (
    String,
    String,
    String,
    i32,
    Option<String>,
    Option<String>,
    bool,
    bool,
    bool,
    bool,
);

pub async fn setup(c: &mut PgConnection, user: &str) -> sqlx::Result<Setup> {
    sqlx::query_as(
        "select c.name, c.currency::text, c.date_format, c.retention_months,
                (select case when f.changed_by = $1::uuid then 'You' else f.changed_by_name end
                 from field_change f where f.entity = 'company' order by f.id desc limit 1),
                (select (f.changed_at at time zone c.time_zone)::date::text
                 from field_change f where f.entity = 'company' order by f.id desc limit 1),
                exists (select from leave_type where archived_at is null),
                exists (select from holiday
                        where extract(year from day) = extract(year from current_date)),
                -- Import people: an import finished, or anyone besides the signed-in HR admin
                exists (select from import_job where status = 'imported')
                  or exists (select from employee e
                             where e.id is distinct from
                                   (select employee_id from app_user where id = $1::uuid)),
                -- Invite your team: any invite sent (filter by company: RLS shows every invite when no company is set)
                exists (select from invite i where i.company_id = c.id)
         from company c",
    )
    .bind(user)
    .fetch_one(c)
    .await
}

pub async fn leave_types(c: &mut PgConnection) -> sqlx::Result<Vec<LeaveType>> {
    sqlx::query_as(
        "select id::text, name, paid, trim_scale(yearly_allowance)::text, carry_over,
                overflow_as_unpaid
         from leave_type where archived_at is null order by name",
    )
    .fetch_all(c)
    .await
}

/// Days a year as typed: empty is None (not tracked); else up to 366 in half or quarter days,
/// written without trailing zeros. `Err` names the field when it isn't such a number.
pub fn days(typed: &str) -> Result<Option<String>, &'static str> {
    let t = typed.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let (whole, frac) = t.split_once('.').unwrap_or((t, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 3 || frac.len() > 2 || !digits(whole) || !digits(frac) {
        return Err("yearly_allowance");
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let frac = frac.trim_end_matches('0');
    if !whole
        .parse::<u32>()
        .is_ok_and(|w| w + u32::from(!frac.is_empty()) <= 366)
    {
        return Err("yearly_allowance");
    }
    Ok(Some(if frac.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{frac}")
    }))
}

/// Saves S4 step 2 in one go: rows without an id are added, the rest updated, and rows marked
/// `archived` archived as they were, each change with its Field history rows in the same transaction.
/// `Ok(Err((row, problem)))` names the first row that didn't validate (`name`,
/// `yearly_allowance` or `taken`); nothing is written then.
pub async fn save_leave_types(
    c: &mut PgConnection,
    user: &str,
    rows: &[LeaveTypeRow],
) -> sqlx::Result<Result<(), (usize, &'static str)>> {
    // locked, so two saves at once can't both diff against the same old values
    // a Leave type as stored, with whether it's archived
    type Stored = (String, String, bool, Option<String>, bool, bool, bool);
    let old: Vec<Stored> = sqlx::query_as(
        "select id::text, name, paid, trim_scale(yearly_allowance)::text, carry_over,
                overflow_as_unpaid, archived_at is not null
         from leave_type for update",
    )
    .fetch_all(&mut *c)
    .await?;
    // names stay taken once archived, since a request may still refer to the type by name
    let mut names: Vec<String> = old
        .iter()
        .filter(|o| !rows.iter().any(|r| r.id == o.0 && r.archived.is_none()))
        .map(|o| o.1.to_lowercase())
        .collect();
    let mut new = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        if r.archived.is_some() {
            continue; // archived below, as it was; an added row removed before saving is dropped
        }
        let name = r.name.trim();
        if name.is_empty() {
            return Ok(Err((i, "name")));
        }
        let Ok(allowance) = days(&r.yearly_allowance) else {
            return Ok(Err((i, "yearly_allowance")));
        };
        if names.contains(&name.to_lowercase()) {
            return Ok(Err((i, "taken")));
        }
        names.push(name.to_lowercase());
        // untracked types have no balance, so nothing to carry over or overflow (TRD §6)
        let tracked = allowance.is_some();
        new.push((
            r,
            name,
            r.paid.is_some(),
            allowance,
            tracked && r.carry_over.is_some(),
            tracked && r.overflow_as_unpaid == "unpaid",
        ));
    }
    // shortcut: swapping two types' names in one save hits unique (company_id, name) and fails
    // the save; fine until someone needs it
    for r in rows.iter().filter(|r| r.archived.is_some()) {
        let Some(o) = old.iter().find(|o| o.0 == r.id) else {
            if r.id.is_empty() {
                continue;
            }
            return Err(sqlx::Error::RowNotFound);
        };
        if o.6 {
            continue;
        }
        let at: String = sqlx::query_scalar(
            "update leave_type set archived_at = now() where id = $1::uuid
             returning archived_at::text",
        )
        .bind(&o.0)
        .fetch_one(&mut *c)
        .await?;
        record(
            c,
            user,
            "leave_type",
            Some(&o.0),
            &["archived_at"],
            &[None],
            &[Some(at)],
        )
        .await?;
    }
    for (r, name, paid, allowance, carry, unpaid) in new {
        let now = [
            Some(name.to_owned()),
            Some(paid.to_string()),
            allowance.clone(),
            Some(carry.to_string()),
            Some(unpaid.to_string()),
        ];
        let was = old.iter().find(|o| o.0 == r.id);
        let id: String = match was {
            None if !r.id.is_empty() => return Err(sqlx::Error::RowNotFound),
            None => {
                sqlx::query_scalar(
                    "insert into leave_type (company_id, name, paid, yearly_allowance, carry_over,
                                             overflow_as_unpaid)
                     select company_id, $2, $3, $4::numeric, $5, $6 from app_user where id = $1::uuid
                     returning id::text",
                )
                .bind(user)
                .bind(name)
                .bind(paid)
                .bind(&allowance)
                .bind(carry)
                .bind(unpaid)
                .fetch_one(&mut *c)
                .await?
            }
            Some(o) => {
                sqlx::query(
                    "update leave_type set name = $2, paid = $3, yearly_allowance = $4::numeric,
                                           carry_over = $5, overflow_as_unpaid = $6
                     where id = $1::uuid",
                )
                .bind(&o.0)
                .bind(name)
                .bind(paid)
                .bind(&allowance)
                .bind(carry)
                .bind(unpaid)
                .execute(&mut *c)
                .await?;
                o.0.clone()
            }
        };
        let before = was.map(|o| {
            [
                Some(o.1.clone()),
                Some(o.2.to_string()),
                o.3.clone(),
                Some(o.4.to_string()),
                Some(o.5.to_string()),
            ]
        });
        let (mut fields, mut olds, mut news) = (vec![], vec![], vec![]);
        for (k, field) in [
            "name",
            "paid",
            "yearly_allowance",
            "carry_over",
            "overflow_as_unpaid",
        ]
        .into_iter()
        .enumerate()
        {
            let b = before.as_ref().and_then(|b| b[k].clone());
            if before.is_none() || b != now[k] {
                fields.push(field);
                olds.push(b);
                news.push(now[k].clone());
            }
        }
        if !fields.is_empty() {
            record(c, user, "leave_type", Some(&id), &fields, &olds, &news).await?;
        }
    }
    Ok(Ok(()))
}

/// Every Holiday of the Company, oldest first: ISO day and name.
pub async fn holidays(c: &mut PgConnection) -> sqlx::Result<Vec<(String, String)>> {
    sqlx::query_as("select day::text, name from holiday order by day")
        .fetch_all(c)
        .await
}

/// Saves S4 step 3: the rows not marked `removed` become the Company's Holidays, days typed in
/// its date format. Each removed Holiday and each added one gets Field history rows (`day`,
/// `name`) in the same transaction; a renamed one is both. `Ok(Err((Some(row), problem)))` names
/// the first row that didn't validate (`day`, `name`, or `taken:<other Holiday's name>`);
/// `Ok(Err((None, message)))` means the Holidays or the date format changed since the form
/// opened (`opened`, from [`holidays_opened`]). Nothing is written then. Rows with neither a day
/// nor a name are skipped.
pub async fn save_holidays(
    c: &mut PgConnection,
    user: &str,
    opened: &str,
    rows: &[HolidayRow],
) -> sqlx::Result<Result<(), (Option<usize>, String)>> {
    // the Company row is locked, so two saves at once can't both diff against the same Holidays
    let format: String = sqlx::query_scalar("select date_format from company for update")
        .fetch_one(&mut *c)
        .await?;
    let old = holidays(c).await?;
    if holidays_opened(&format, &old) != opened {
        return Ok(Err((
            None,
            "Holidays or the date format changed since you opened this page, maybe in another tab. Nothing was saved: reload the page, then make your change again.".into(),
        )));
    }
    let mut new: Vec<(String, String)> = vec![];
    for (i, r) in rows.iter().enumerate() {
        let name = r.name.trim();
        if r.removed.is_some() || (name.is_empty() && r.day.trim().is_empty()) {
            continue;
        }
        let Some(day) = parse_date(&r.day, &format) else {
            return Ok(Err((Some(i), "day".into())));
        };
        if name.is_empty() {
            return Ok(Err((Some(i), "name".into())));
        }
        if let Some((_, other)) = new.iter().find(|(d, _)| *d == day) {
            return Ok(Err((Some(i), format!("taken:{other}"))));
        }
        new.push((day, name.to_owned()));
    }
    let gone: Vec<&(String, String)> = old.iter().filter(|o| !new.contains(o)).collect();
    let added: Vec<&(String, String)> = new.iter().filter(|n| !old.contains(n)).collect();
    let days = |l: &[&(String, String)]| l.iter().map(|h| h.0.clone()).collect::<Vec<_>>();
    let names = |l: &[&(String, String)]| l.iter().map(|h| h.1.clone()).collect::<Vec<_>>();
    sqlx::query("delete from holiday where day = any($1::date[])")
        .bind(days(&gone))
        .execute(&mut *c)
        .await?;
    sqlx::query(
        "insert into holiday (company_id, day, name)
         select u.company_id, h.day, h.name
         from app_user u, unnest($2::date[], $3::text[]) as h (day, name) where u.id = $1::uuid",
    )
    .bind(user)
    .bind(days(&added))
    .bind(names(&added))
    .execute(&mut *c)
    .await?;
    for (h, was) in gone
        .iter()
        .map(|h| (h, true))
        .chain(added.iter().map(|h| (h, false)))
    {
        let (then, now) = if was {
            ([Some(h.0.clone()), Some(h.1.clone())], [None, None])
        } else {
            ([None, None], [Some(h.0.clone()), Some(h.1.clone())])
        };
        record(c, user, "holiday", None, &["day", "name"], &then, &now).await?;
    }
    Ok(Ok(()))
}

/// The Company's active Departments (`kinds` false) or Document kinds (`kinds` true), by name.
/// A Department is never sensitive.
pub async fn named(c: &mut PgConnection, kinds: bool) -> sqlx::Result<Vec<Named>> {
    sqlx::query_as(if kinds {
        "select id::text, name, sensitive from document_kind where archived_at is null order by name"
    } else {
        "select id::text, name, false from department where archived_at is null order by name"
    })
    .fetch_all(c)
    .await
}

/// Saves S19's Departments (`kinds` false: add, rename, archive) or Document kinds (`kinds`
/// true: add and archive; a saved kind's name and sensitivity are kept as they are, since
/// Documents already filed under it rely on them). Each change gets its Field history rows in the
/// same transaction. `Ok(Err((row, problem)))` names the first row that didn't validate (`name`
/// or `taken`); nothing is written then.
pub async fn save_named(
    c: &mut PgConnection,
    user: &str,
    kinds: bool,
    rows: &[ListRow],
) -> sqlx::Result<Result<(), (usize, &'static str)>> {
    let table = if kinds { "document_kind" } else { "department" };
    // locked, so two saves at once can't both diff against the same old values
    let old: Vec<(String, String, bool)> = sqlx::query_as(if kinds {
        "select id::text, name, archived_at is not null from document_kind for update"
    } else {
        "select id::text, name, archived_at is not null from department for update"
    })
    .fetch_all(&mut *c)
    .await?;
    let kept = |id: &str| !kinds && rows.iter().any(|r| r.id == id && r.archived.is_none());
    // names stay taken once archived, so Field history and Employees that name one stay clear
    let mut names: Vec<String> = old
        .iter()
        .filter(|o| !kept(&o.0))
        .map(|o| o.1.to_lowercase())
        .collect();
    let mut new = vec![];
    for (i, r) in rows.iter().enumerate() {
        if r.archived.is_some() || (kinds && !r.id.is_empty()) {
            continue;
        }
        let name = r.name.trim();
        if name.is_empty() {
            return Ok(Err((i, "name")));
        }
        if names.contains(&name.to_lowercase()) {
            return Ok(Err((i, "taken")));
        }
        names.push(name.to_lowercase());
        new.push((r, name));
    }
    for r in rows
        .iter()
        .filter(|r| r.archived.is_some() && !r.id.is_empty())
    {
        let Some(o) = old.iter().find(|o| o.0 == r.id) else {
            return Err(sqlx::Error::RowNotFound);
        };
        if o.2 {
            continue;
        }
        let at: String = sqlx::query_scalar(if kinds {
            "update document_kind set archived_at = now() where id = $1::uuid
             returning archived_at::text"
        } else {
            "update department set archived_at = now() where id = $1::uuid
             returning archived_at::text"
        })
        .bind(&o.0)
        .fetch_one(&mut *c)
        .await?;
        record(
            c,
            user,
            table,
            Some(&o.0),
            &["archived_at"],
            &[None],
            &[Some(at)],
        )
        .await?;
    }
    // shortcut: swapping two Departments' names in one save hits unique (company_id, name) and
    // fails the save; fine until someone needs it
    for (r, name) in new {
        if r.id.is_empty() {
            let sensitive = kinds && r.sensitive.is_some();
            let q = sqlx::query_scalar(if kinds {
                "insert into document_kind (company_id, name, sensitive)
                 select company_id, $2, $3 from app_user where id = $1::uuid returning id::text"
            } else {
                "insert into department (company_id, name)
                 select company_id, $2 from app_user where id = $1::uuid returning id::text"
            })
            .bind(user)
            .bind(name);
            let q = if kinds { q.bind(sensitive) } else { q };
            let id: String = q.fetch_one(&mut *c).await?;
            let (fields, news): (&[&str], Vec<Option<String>>) = if kinds {
                (
                    &["name", "sensitive"],
                    vec![Some(name.into()), Some(sensitive.to_string())],
                )
            } else {
                (&["name"], vec![Some(name.into())])
            };
            record(
                c,
                user,
                table,
                Some(&id),
                fields,
                &vec![None; fields.len()],
                &news,
            )
            .await?;
            continue;
        }
        let Some(o) = old.iter().find(|o| o.0 == r.id) else {
            return Err(sqlx::Error::RowNotFound);
        };
        if o.1 != name {
            sqlx::query("update department set name = $2 where id = $1::uuid")
                .bind(&o.0)
                .bind(name)
                .execute(&mut *c)
                .await?;
            record(
                c,
                user,
                table,
                Some(&o.0),
                &["name"],
                &[Some(o.1.clone())],
                &[Some(name.into())],
            )
            .await?;
        }
    }
    Ok(Ok(()))
}

/// Every Company-level Field history row, newest first, in one query (TRD §13).
// shortcut: no paging, fine while a Company's settings history is short; page it if it grows
pub async fn history(c: &mut PgConnection) -> sqlx::Result<Vec<Change>> {
    type Row = (
        String,
        String,
        String,
        Option<String>,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select co.date_format, co.number_format, f.entity, coalesce(t.name, d.name, k.name),
                f.field, f.old_value, f.new_value, f.changed_by_name,
                (f.changed_at at time zone co.time_zone)::date::text
         from field_change f
         join company co on co.id = f.company_id
         left join leave_type t on f.entity = 'leave_type' and t.id = f.entity_id
         left join department d on f.entity = 'department' and d.id = f.entity_id
         left join document_kind k on f.entity = 'document_kind' and k.id = f.entity_id
         where f.employee_id is null
         order by f.changed_at desc, f.id desc",
    )
    .fetch_all(c)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(df, nf, entity, name, field, old, new, by, at)| {
            let fmt = |v: Option<String>| v.map(|v| shown(&field, &v, &df, &nf));
            let (old, new) = match field.as_str() {
                // the label says it, and the entry's day is when
                "archived_at" => (None, None),
                // an empty allowance is "no limit", so a new Leave type without one still reads
                "yearly_allowance" => (fmt(old), Some(fmt(new).unwrap_or("No limit".into()))),
                _ => (fmt(old), fmt(new)),
            };
            let what = match (entity.as_str(), name) {
                ("company", _) => "Company".into(),
                ("holiday", _) => "Holiday".into(),
                ("leave_type", Some(n)) => format!("Leave type {n}"),
                ("department", Some(n)) => format!("Department {n}"),
                ("document_kind", Some(n)) => format!("Document kind {n}"),
                (e, _) => e.replace('_', " "),
            };
            let by = by.unwrap_or_else(|| "Someone".into());
            (
                what,
                label(&field).into(),
                old,
                new,
                by,
                crate::format::date(&at, &df),
            )
        })
        .collect())
}

/// A Company-level field's name in S19's words.
fn label(field: &str) -> &str {
    match field {
        "name" => "Name",
        "currency" => "Currency",
        "date_format" => "Date format",
        "number_format" => "Number format",
        "retention_months" => "Records of people who leave kept for",
        "time_zone" => "Time zone",
        "confirmed" => "Saved with no changes",
        "day" => "Date",
        "paid" => "Paid",
        "yearly_allowance" => "Days a year",
        "carry_over" => "Carries over unused days",
        "overflow_as_unpaid" => "When days run out",
        "sensitive" => "Sensitive",
        "archived_at" => "Archived",
        f => f,
    }
}

/// A stored Field history value in the Company's formats.
fn shown(field: &str, v: &str, date_format: &str, number_format: &str) -> String {
    let yes = |v: &str| if v == "true" { "Yes" } else { "No" };
    match field {
        "day" => crate::format::date(v, date_format),
        "yearly_allowance" => format!("{} days", crate::format::number(v, number_format)),
        "retention_months" => format!("{v} months"),
        "paid" | "carry_over" | "sensitive" => yes(v).into(),
        "overflow_as_unpaid" if v == "true" => "Book the rest unpaid".into(),
        "overflow_as_unpaid" => "Block the request".into(),
        "date_format" => DATE_FORMATS
            .iter()
            .find(|f| f.0 == v)
            .map_or(v.into(), |f| f.1.into()),
        _ => v.into(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn history_values_read_in_the_company_formats() {
        let s = |f, v| super::shown(f, v, "DD/MM/YYYY", "1.234,56");
        assert_eq!(s("day", "2026-12-25"), "25/12/2026");
        assert_eq!(s("yearly_allowance", "12.5"), "12,5 days");
        assert_eq!(s("retention_months", "24"), "24 months");
        assert_eq!(s("sensitive", "false"), "No");
        assert_eq!(s("overflow_as_unpaid", "true"), "Book the rest unpaid");
        assert_eq!(s("date_format", "MM/DD/YYYY"), "11/22/2025");
        assert_eq!(s("name", "Annual"), "Annual");
    }
}

/// S20 (#75) for an HR admin (`ViewAccessLog`), None for anyone else: the newest `limit`
/// reveals of `person`'s values by `viewer` ("" for anyone), and the people and viewers
/// in the whole log, for its filters. It names what was revealed, never the value.
pub async fn access_log(
    c: &mut PgConnection,
    user: &str,
    person: &str,
    viewer: &str,
    limit: i64,
) -> sqlx::Result<Option<Reveals>> {
    use crate::authorize::{Action, Target, actor, authorize};
    let me = actor(c, user).await?;
    if authorize(&me, Action::ViewAccessLog, &Target::Company).is_err() {
        return Ok(None);
    }
    type Row = (
        String,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select to_char(v.viewed_at at time zone co.time_zone, 'YYYY-MM-DD'),
                to_char(v.viewed_at at time zone co.time_zone, 'HH24:MI'),
                coalesce(e.first_name || ' ' || e.last_name, ''), v.field, k.name, d.filename,
                v.viewed_by_name, co.date_format
         from sensitive_view v
         join company co on co.id = v.company_id
         left join employee e on e.id = v.employee_id
         left join document d on v.field like 'document:%' and d.id::text = substr(v.field, 10)
         left join document_kind k on k.id = d.kind_id
         where ($1 = '' or v.employee_id::text = $1) and ($2 = '' or v.viewed_by::text = $2)
         order by v.viewed_at desc, v.id desc
         limit $3",
    )
    .bind(person)
    .bind(viewer)
    .bind(limit)
    .fetch_all(&mut *c)
    .await?;
    let people = sqlx::query_as(
        "select distinct e.id::text, e.first_name || ' ' || e.last_name
         from sensitive_view v join employee e on e.id = v.employee_id order by 2, 1",
    )
    .fetch_all(&mut *c)
    .await?;
    let viewers = sqlx::query_as(
        "select id, name from (select distinct on (viewed_by) viewed_by::text as id,
                                      viewed_by_name as name
                               from sensitive_view where viewed_by is not null
                               order by viewed_by, viewed_at desc) x
         order by name, id",
    )
    .fetch_all(&mut *c)
    .await?;
    let rows = rows
        .into_iter()
        .map(|(day, time, who, field, kind, filename, by, df)| {
            let what = match (field.as_str(), kind, filename) {
                ("pay", ..) => "Pay".to_owned(),
                ("access_log_export", ..) => "Access log export".to_owned(),
                ("payroll_export", ..) => "Payroll export".to_owned(),
                ("payroll_export_again", ..) => "Payroll export, downloaded again".to_owned(),
                ("data_download", ..) => "Data download".to_owned(),
                (_, Some(k), Some(f)) => format!("{k} document ({f})"),
                (f, ..) if f.starts_with("document:") => "Document".to_owned(),
                (f, ..) => crate::SENSITIVE
                    .iter()
                    .find(|(s, _)| *s == f)
                    .map_or_else(|| f.replace('_', " "), |(_, l)| (*l).to_owned()),
            };
            (
                format!("{} {time}", crate::format::date(&day, &df)),
                who,
                what,
                by,
            )
        })
        .collect();
    Ok(Some(Reveals {
        rows,
        people,
        viewers,
    }))
}

/// S20's CSV export: every matching reveal, logged as a view first (no log row, no file).
pub async fn export_access_log(
    c: &mut PgConnection,
    user: &str,
    person: &str,
    viewer: &str,
) -> sqlx::Result<Option<Reveals>> {
    let Some(log) = access_log(c, user, person, viewer, i64::MAX).await? else {
        return Ok(None);
    };
    let logged = sqlx::query(
        "insert into sensitive_view (company_id, field, viewed_by, viewed_by_name)
         select u.company_id, 'access_log_export', u.id,
                coalesce(e.first_name || ' ' || e.last_name, u.email::text)
         from app_user u left join employee e on e.id = u.employee_id
         where u.id = $1::uuid",
    )
    .bind(user)
    .execute(c)
    .await?
    .rows_affected();
    if logged != 1 {
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(Some(log))
}

/// One quoted CSV cell. One a spreadsheet would run as a formula (`=`, `+`, `-`, `@`, tab, CR)
/// gets a leading `'`.
pub fn csv_cell(v: &str) -> String {
    // A negative number like -1,234.50 can't run as a formula, so it stays a number (#216).
    let negative_number = v.strip_prefix('-').is_some_and(|n| {
        n.starts_with(|c: char| c.is_ascii_digit())
            && n.chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    });
    let v = if !negative_number && v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_owned()
    };
    format!("\"{}\"", v.replace('"', "\"\""))
}

/// S20's export: a header, then one line per reveal. Every cell is quoted, and one a
/// spreadsheet would run as a formula gets a leading `'` (names are typed by users).
pub fn access_csv(rows: &[(String, String, String, String)]) -> String {
    let cell = |v: &str| csv_cell(v);
    let mut out = String::from("When,Person,What,Revealed by\r\n");
    for (a, b, c, d) in rows {
        out += &[a, b, c, d].map(|v| cell(v)).join(",");
        out += "\r\n";
    }
    out
}

#[cfg(test)]
mod access_csv_tests {
    #[test]
    fn cells_are_quoted_and_formulas_defused() {
        let rows = [(
            "2026-12-02 09:15".to_owned(),
            "=HYPERLINK(\"x\")".to_owned(),
            "Tax ID".to_owned(),
            "Lee, Jordan".to_owned(),
        )];
        assert_eq!(
            super::access_csv(&rows),
            "When,Person,What,Revealed by\r\n\"2026-12-02 09:15\",\"'=HYPERLINK(\"\"x\"\")\",\"Tax ID\",\"Lee, Jordan\"\r\n"
        );
    }
}
