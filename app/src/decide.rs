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

/// A waiting change: item, field, was, new, employee, who, first name, job title, sent on, and
/// the last change to the record (field, day, author).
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
    sqlx::query_scalar(
        "select count(*) from change_request_item i join change_request r on r.id = i.request_id
         where r.status = 'pending' and i.status = 'pending'",
    )
    .fetch_one(c)
    .await
    .map(Some)
}

/// Every proposed change waiting for HR, oldest first. None for anyone who may not decide them.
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
                    coalesce(l.approved_by_name, l.changed_by_name)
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
    Ok(Some(
        rows.into_iter()
            .map(
                |(id, field, was, new, employee, who, first, title, sent, last, day, by)| {
                    let shown =
                        |v: Option<String>| v.map(|v| crate::phone::shown(&field, &v, &fmt));
                    Approval {
                        id,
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
