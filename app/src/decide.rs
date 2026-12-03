//! S7 approvals (#108): HR approves or declines one proposed change at a time, or undoes the
//! decision. Approving writes the value and its Field history row in the same transaction.
//! Server only.
// shortcut: personal fields and existing Emergency contacts only; bank and ID come with #111
// shortcut: a stale proposed change is written as is; the conflict callout is #110

use crate::authorize::{Action, Target, actor, authorize};
use crate::format::date;
use crate::inbox::Approval;
use crate::tray::{Field, parse};
use sqlx::PgConnection;

const DECIDED: &str = "This was decided already. Reload to see the inbox now.";
const CHANGED: &str = "This changed since you approved it, so it can't be undone.";
const NOT_HERE: &str = "That detail can't be decided here yet.";
const ALREADY: &str = "This request was decided already.";

/// What S12's decision did: how many Proposed changes joined the record, and how many were
/// declined.
#[derive(Debug)]
pub struct Decided {
    pub approved: usize,
    pub declined: usize,
}

/// A waiting change: item, field, was, new, employee, who, first name, job title, sent on, and
/// the last change to the record (field, day, author), and its Change request.
type Queued = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

/// S12's request: employee, who, first name, job title, sent on, status, who decided it, whether
/// the asking User did, and the Company's date format.
type Head = (
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    bool,
    String,
);

/// S12's Proposed change: id, field, was, new, decision, HR's note.
type Item = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
);

/// An item being decided: field, employee, was, new, status, request, first name, company.
type Held = (
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    String,
    String,
);

async fn allowed(c: &mut PgConnection, user: &str) -> sqlx::Result<bool> {
    let me = actor(c, user).await?;
    Ok(authorize(&me, Action::DecideChange, &Target::Company).is_ok())
}

/// What a field of Field history is called: the tray's label, or the column spelled out.
fn named(field: &str) -> String {
    if crate::tray::PERSONAL.contains(&field) {
        crate::phone::label(field).to_owned()
    } else {
        field.replace('_', " ")
    }
}

/// The count on the rail: changes waiting for HR. None for anyone who may not decide them.
pub async fn count(c: &mut PgConnection, user: &str) -> sqlx::Result<Option<i64>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    // a Change request of several Proposed changes is one item (S12), so count requests
    sqlx::query_scalar(
        "select count(distinct r.id) from change_request_item i join change_request r on r.id = i.request_id
         where r.status = 'pending' and i.status = 'pending'",
    )
    .fetch_one(c)
    .await
    .map(Some)
}

/// Every proposed change waiting for HR, oldest first; a Change request with several is one
/// item (`count` > 1, `id` the request's) that opens S12. None for anyone who may not decide them.
pub async fn pending(c: &mut PgConnection, user: &str) -> sqlx::Result<Option<Vec<Approval>>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    let fmt: String = sqlx::query_scalar("select date_format from company")
        .fetch_one(&mut *c)
        .await?;
    // the last change to the record: its field, day and author (all null when it has none)
    let rows: Vec<Queued> = sqlx::query_as(
        "select i.id::text, i.field, i.old_value, i.new_value, r.employee_id::text,
                    e.first_name || ' ' || e.last_name, e.first_name, coalesce(e.job_title, ''),
                    (r.submitted_at at time zone co.time_zone)::date::text,
                    l.field, (l.changed_at at time zone co.time_zone)::date::text,
                    coalesce(l.approved_by_name, l.changed_by_name), r.id::text
             from change_request_item i
             join change_request r on r.id = i.request_id
             join employee e on e.id = r.employee_id
             join company co on co.id = r.company_id
             left join lateral (select f.field, f.changed_at, f.approved_by_name, f.changed_by_name
                                from field_change f where f.employee_id = r.employee_id
                                  and f.entity not in ('change_request', 'change_request_item')
                                order by f.id desc limit 1) l on true
             where r.status = 'pending' and i.status = 'pending'
             order by r.submitted_at, i.field",
    )
    .fetch_all(c)
    .await?;
    let of = |request: &str| rows.iter().filter(|r| r.12 == request).count();
    let counts: Vec<usize> = rows.iter().map(|r| of(&r.12)).collect();
    let mut seen = std::collections::HashSet::new();
    Ok(Some(
        rows.into_iter()
            .zip(counts)
            // a request of several: its first change stands for it
            .filter(|(r, n)| *n == 1 || seen.insert(r.12.clone()))
            .map(
                |(
                    (
                        id,
                        field,
                        was,
                        new,
                        employee,
                        who,
                        first,
                        title,
                        sent,
                        last,
                        day,
                        by,
                        request,
                    ),
                    count,
                )| {
                    let id = if count > 1 { request } else { id };
                    let shown =
                        |v: Option<String>| v.map(|v| crate::phone::shown(&field, &v, &fmt));
                    Approval {
                        id,
                        count,
                        employee,
                        who,
                        first,
                        title,
                        label: named(&field),
                        was: shown(was),
                        new: shown(new),
                        sent: date(&sent, &fmt),
                        last: last
                            .zip(day)
                            .map(|(f, d)| {
                                format!(
                                    "{}, {}. By {}",
                                    named(&f),
                                    date(&d, &fmt),
                                    by.unwrap_or_default()
                                )
                            })
                            .unwrap_or_default(),
                    }
                },
            )
            .collect(),
    ))
}

/// One `field_change` row for a decision on request `request`: the change as the Employee's own
/// (submitter changed it, `user` approved it), or with `undo` HR's own revert.
async fn history(
    c: &mut PgConnection,
    user: &str,
    request: &str,
    (entity, entity_id, field): (&str, &str, &str),
    (old, new): (&str, &str),
    undo: bool,
) -> sqlx::Result<()> {
    let some = |v: &str| (!v.is_empty()).then(|| v.to_owned());
    sqlx::query(
        "insert into field_change (company_id, employee_id, entity, entity_id, field, old_value,
                                   new_value, source, changed_by, approved_by, changed_by_name,
                                   approved_by_name, change_request_id)
         select r.company_id, r.employee_id, $3, $4::uuid, $5, $6, $7,
                case when $8 then 'manual' else 'self_service' end::change_source,
                case when $8 then au.id else r.submitted_by end,
                case when $8 then null else au.id end,
                case when $8 then ae.first_name || ' ' || ae.last_name
                     else se.first_name || ' ' || se.last_name end,
                case when $8 then null else ae.first_name || ' ' || ae.last_name end, r.id
         from change_request r
         join app_user au on au.id = $1::uuid join employee ae on ae.id = au.employee_id
         left join app_user su on su.id = r.submitted_by left join employee se on se.id = su.employee_id
         where r.id = $2::uuid",
    )
    .bind(user)
    .bind(request)
    .bind(entity)
    .bind(entity_id)
    .bind(field)
    .bind(some(old))
    .bind(some(new))
    .bind(undo)
    .execute(c)
    .await
    .map(|_| ())
}

/// Sets `field` of Employee `id` to `value` and bumps their version, writing its history row.
/// `Err` when the field can't be written; nothing is changed then.
async fn write(
    c: &mut PgConnection,
    user: &str,
    request: &str,
    (id, field): (&str, &str),
    value: &str,
    // Some(v) when the record must still hold v: an undo of what was approved
    expect: Option<&str>,
) -> sqlx::Result<Result<(), &'static str>> {
    let undo = expect.is_some();
    let Some(f) = parse(field) else {
        return Ok(Err(NOT_HERE));
    };
    let was: Option<String> = match f {
        Field::Personal(col) => {
            let ty = match col {
                "date_of_birth" => "date",
                "personal_email" => "citext",
                _ => "text",
            };
            let was: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "select coalesce({col}::text, '') from employee where id::text = $1"
            )))
            .bind(id)
            .fetch_one(&mut *c)
            .await?;
            if expect.is_some_and(|e| e != was) {
                return Ok(Err(CHANGED));
            }
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "update employee set {col} = nullif($2, '')::{ty} where id::text = $1"
            )))
            .bind(id)
            .bind(value)
            .execute(&mut *c)
            .await?;
            Some(was)
        }
        Field::Contact(cid, col) => {
            let was: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "select coalesce({col}::text, '') from emergency_contact
                 where employee_id::text = $1 and id::text = $2"
            )))
            .bind(id)
            .bind(cid)
            .fetch_optional(&mut *c)
            .await?;
            if expect.is_some_and(|e| was.as_deref().is_some_and(|w| w != e)) {
                return Ok(Err(CHANGED));
            }
            if was.is_some() {
                sqlx::query(sqlx::AssertSqlSafe(format!(
                    "update emergency_contact set {col} = nullif($3, '') where employee_id::text = $1 and id::text = $2"
                )))
                .bind(id)
                .bind(cid)
                .bind(value)
                .execute(&mut *c)
                .await?;
            }
            was
        }
    };
    let Some(was) = was else {
        return Ok(Err("That contact was removed. Nothing was changed."));
    };
    sqlx::query("update employee set version = version + 1 where id::text = $1")
        .bind(id)
        .execute(&mut *c)
        .await?;
    let e = match f {
        Field::Personal(col) => ("employee", id, col),
        Field::Contact(cid, col) => ("emergency_contact", cid, col),
    };
    history(c, user, request, e, (&was, value), undo)
        .await
        .map(Ok)
}

/// HR's decision on one proposed change: `verdict` is "approve", "decline" (with a `note` the
/// Employee sees) or "undo" (puts a decision back to pending, and the old value back on the
/// record). `Ok((what happened, whether it can be undone))`, or `Err` with the refusal, in
/// which case nothing was written. None for anyone who may not decide changes.
pub async fn decide(
    c: &mut PgConnection,
    user: &str,
    item: &str,
    verdict: &str,
    note: &str,
) -> sqlx::Result<Option<Result<(String, bool), String>>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    let held: Option<Held> = sqlx::query_as(
        "select i.field, r.employee_id::text, i.old_value, i.new_value, i.status::text,
                    r.id::text, e.first_name, i.company_id::text
             from change_request_item i join change_request r on r.id = i.request_id
             join employee e on e.id = r.employee_id
             where i.id::text = $1 and r.status <> 'draft' and e.delete_after is null
             for update of i, r",
    )
    .bind(item)
    .fetch_optional(&mut *c)
    .await?;
    let Some((field, id, old, new, status, request, first, _)) = held else {
        return Ok(Some(Err(DECIDED.to_owned())));
    };
    let (old, new) = (old.unwrap_or_default(), new.unwrap_or_default());
    let name = format!("{first}'s {}", named(&field).to_lowercase());
    let r = match (verdict, status.as_str()) {
        ("approve", "pending") => {
            if let Err(m) = write(c, user, &request, (&id, &field), &new, None).await? {
                return Ok(Some(Err(m.to_owned())));
            }
            set(c, user, item, "approved", None).await?;
            (format!("Approved {name}"), true)
        }
        ("decline", "pending") => {
            let note = note.trim();
            if note.is_empty() {
                return Ok(Some(Err(format!(
                    "Add a note for {first}: they will see why."
                ))));
            }
            set(c, user, item, "declined", Some(note)).await?;
            (format!("Declined {name}"), true)
        }
        ("undo", "approved" | "declined") => {
            let twice: bool = sqlx::query_scalar(
                "select exists (select from change_request_item i join change_request r on r.id = i.request_id
                                where r.employee_id::text = $1 and i.field = $2 and i.id::text <> $3
                                  and (i.status = 'pending' and r.status = 'pending'))",
            )
            .bind(&id)
            .bind(&field)
            .bind(item)
            .fetch_one(&mut *c)
            .await?;
            if twice {
                return Ok(Some(Err(
                    "A newer change to this is waiting, so this can't be undone.".to_owned(),
                )));
            }
            if status == "approved"
                && let Err(m) = write(c, user, &request, (&id, &field), &old, Some(&new)).await?
            {
                return Ok(Some(Err(m.to_owned())));
            }
            set(c, user, item, "pending", None).await?;
            (format!("Put {name} back in the inbox"), false)
        }
        _ => return Ok(Some(Err(DECIDED.to_owned()))),
    };
    sqlx::query(
        "update change_request r set status = case when exists (select from change_request_item i
             where i.request_id = r.id and i.status = 'pending') then 'pending' else 'decided' end::request_status
         where r.id::text = $1",
    )
    .bind(&request)
    .execute(c)
    .await?;
    Ok(Some(Ok(r)))
}

/// S12's Change request: who sent it and when, each Proposed change with its outcome, and
/// what the record still misses. Some(None) when there is no such request; None for anyone
/// who may not decide changes.
pub async fn review(
    c: &mut PgConnection,
    user: &str,
    request: &str,
) -> sqlx::Result<Option<Option<crate::review::Review>>> {
    use crate::review::{Proposed, Review};
    if !allowed(c, user).await? {
        return Ok(None);
    }
    let head: Option<Head> =
        sqlx::query_as(
            "select r.employee_id::text, e.first_name || ' ' || e.last_name, e.first_name,
                    coalesce(e.job_title, ''), (r.submitted_at at time zone co.time_zone)::date::text,
                    r.status::text,
                    (select de.first_name || ' ' || de.last_name from change_request_item i
                     join app_user du on du.id = i.decided_by join employee de on de.id = du.employee_id
                     where i.request_id = r.id and i.decided_by is not null limit 1),
                    exists (select from change_request_item i where i.request_id = r.id
                            and i.decided_by = $2::uuid),
                    co.date_format
             from change_request r join employee e on e.id = r.employee_id
             join company co on co.id = r.company_id
             where r.id::text = $1 and r.status <> 'draft'",
        )
        .bind(request)
        .bind(user)
        .fetch_optional(&mut *c)
        .await?;
    let Some((employee, who, first, title, sent, status, decided_by, mine, fmt)) = head else {
        return Ok(Some(None));
    };
    let items: Vec<Item> = sqlx::query_as(
        "select id::text, field, old_value, new_value, status::text, decline_note
             from change_request_item where request_id::text = $1 order by field",
    )
    .bind(request)
    .fetch_all(&mut *c)
    .await?;
    let missing = crate::employees::missing(c, &employee)
        .await?
        .unwrap_or_default();
    let shown = |f: &str, v: Option<String>| {
        v.filter(|v| !v.is_empty())
            .map(|v| crate::phone::shown(f, &v, &fmt))
    };
    Ok(Some(Some(Review {
        request: request.to_owned(),
        employee,
        who,
        first,
        title,
        sent: date(&sent, &fmt),
        decided: status == "decided",
        decided_by: decided_by.filter(|_| !mine),
        items: items
            .into_iter()
            .map(|(id, field, was, new, status, note)| Proposed {
                id,
                contact: field.starts_with("contact:"),
                label: crate::phone::label(&field).to_owned(),
                was: shown(&field, was),
                new: shown(&field, new),
                status,
                note,
            })
            .collect(),
        missing,
    })))
}

/// S12 (#109): HR's decision on a whole Change request. Every pending Proposed change is
/// approved, except those in `declined` (item, note the Employee sees), in one transaction:
/// `Err` is the refusal, with nothing written. None for anyone who may not decide changes.
pub async fn decide_request(
    c: &mut PgConnection,
    user: &str,
    request: &str,
    declined: &[(String, String)],
) -> sqlx::Result<Option<Result<Decided, String>>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    // (item, field, new value, employee, first name)
    let items: Vec<(String, String, Option<String>, String, String)> = sqlx::query_as(
        "select i.id::text, i.field, i.new_value, r.employee_id::text, e.first_name
         from change_request_item i join change_request r on r.id = i.request_id
         join employee e on e.id = r.employee_id
         where r.id::text = $1 and r.status = 'pending' and i.status = 'pending'
           and e.delete_after is null
         order by i.field
         for update of i, r",
    )
    .bind(request)
    .fetch_all(&mut *c)
    .await?;
    let Some((_, _, _, id, first)) = items.first().cloned() else {
        return Ok(Some(Err(ALREADY.to_owned())));
    };
    if declined
        .iter()
        .any(|(d, _)| !items.iter().any(|i| &i.0 == d))
    {
        return Ok(Some(Err(ALREADY.to_owned())));
    }
    if declined.iter().any(|(_, note)| note.trim().is_empty()) {
        return Ok(Some(Err(format!(
            "Add a note to each change you decline: {first} will see why."
        ))));
    }
    // a savepoint, so a refusal part-way undoes the changes already written
    let mut tx = sqlx::Connection::begin(&mut *c).await?;
    for (item, field, new, ..) in &items {
        match declined.iter().find(|(d, _)| d == item) {
            Some((_, note)) => set(&mut tx, user, item, "declined", Some(note.trim())).await?,
            None => {
                let value = new.as_deref().unwrap_or_default();
                if let Err(m) = write(&mut tx, user, request, (&id, field), value, None).await? {
                    return Ok(Some(Err(m.to_owned())));
                }
                set(&mut tx, user, item, "approved", None).await?;
            }
        }
    }
    sqlx::query("update change_request set status = 'decided' where id::text = $1")
        .bind(request)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(Ok(Decided {
        approved: items.len() - declined.len(),
        declined: declined.len(),
    })))
}

async fn set(
    c: &mut PgConnection,
    user: &str,
    item: &str,
    status: &str,
    note: Option<&str>,
) -> sqlx::Result<()> {
    let undo = status == "pending";
    sqlx::query(
        "update change_request_item set status = $2::decision, decline_note = $3,
             decided_by = case when $4 then null else $5::uuid end,
             decided_at = case when $4 then null else now() end
         where id::text = $1",
    )
    .bind(item)
    .bind(status)
    .bind(note)
    .bind(undo)
    .bind(user)
    .execute(c)
    .await
    .map(|_| ())
}
