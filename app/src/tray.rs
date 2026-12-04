//! The changes tray (#107): an Employee's proposed edits to their own details. Unsent edits are
//! one `draft` change request; sending makes it `pending` for HR. Nothing here touches the
//! record itself: that is HR's decision (S12). Server only.

use crate::auth::valid_email;
use crate::format::parse_date;
use crate::phone::Changes;
use sqlx::PgConnection;

/// The personal fields an Employee may propose, as `employee` columns.
pub const PERSONAL: [&str; 4] = ["phone", "personal_email", "address", "date_of_birth"];
const PART: [&str; 3] = ["name", "relationship", "phone"];

const GONE: &str = "That contact was removed. Reload to see the current list.";

/// What `field` is about: `Personal(column)`, `Sensitive(column)` of `employee_sensitive`
/// (#111), or `Contact(id or "new", column)` for `contact:<id>.<column>`.
#[derive(Clone, Copy)]
pub(crate) enum Field<'a> {
    Personal(&'static str),
    Sensitive(&'static str),
    Contact(&'a str, &'static str),
    /// An Employee's upload (#112): the Document's id once approved
    Document(&'a str),
}

pub(crate) fn parse(field: &str) -> Option<Field<'_>> {
    if let Some(f) = PERSONAL.iter().find(|f| **f == field) {
        return Some(Field::Personal(f));
    }
    if let Some((f, _)) = crate::phone::BANK.iter().find(|(f, _)| *f == field) {
        return Some(Field::Sensitive(f));
    }
    if let Some(doc) = field.strip_prefix("document:") {
        return Some(Field::Document(doc));
    }
    let (id, part) = field.strip_prefix("contact:")?.split_once('.')?;
    let part = PART.iter().find(|p| **p == part)?;
    Some(Field::Contact(id, part))
}

/// The refusal for a typed value, or None when it's fine.
fn problem(field: &Field, v: &str) -> Option<&'static str> {
    let n = v.chars().count();
    match field {
        Field::Personal("phone") | Field::Contact(_, "phone") if !(1..=50).contains(&n) => {
            Some("Enter a phone number, up to 50 characters.")
        }
        Field::Personal("personal_email") if !valid_email(v) => {
            Some("Enter a valid email address.")
        }
        Field::Personal("address") if !(1..=500).contains(&n) => {
            Some("Enter your address, up to 500 characters.")
        }
        Field::Personal("date_of_birth") if parse_date(v, "YYYY-MM-DD").is_none() => {
            Some("Enter a real date.")
        }
        Field::Contact(_, "name") if !(1..=200).contains(&n) => {
            Some("Enter their name, up to 200 characters.")
        }
        Field::Contact(_, "relationship") if n > 100 => {
            Some("Keep the relationship to 100 characters.")
        }
        Field::Sensitive(_) if !(1..=100).contains(&n) => {
            Some("Enter the number, up to 100 characters.")
        }
        _ => None,
    }
}

/// A Proposed change's value as it may be shown: masked for Bank and ID (TRD §4).
pub(crate) fn hide(field: &str, v: Option<String>) -> Option<String> {
    match parse(field) {
        Some(Field::Sensitive(col)) => v.map(|v| crate::employees::mask(col, &v)),
        _ => v,
    }
}

/// One `field_change` row for the tray, in the caller's transaction. Bank and ID values never
/// go in (TRD §4): the row records only that the field changed.
pub(crate) async fn audit(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    (entity, entity_id, field): (&str, &str, &str),
    (old, new): (Option<&str>, Option<&str>),
    request: &str,
) -> sqlx::Result<()> {
    let (old, new) = match parse(field) {
        Some(Field::Sensitive(_)) => (None, None),
        _ => (old, new),
    };
    sqlx::query(
        "insert into field_change (company_id, employee_id, entity, entity_id, field, old_value,
                                   new_value, source, changed_by, changed_by_name, change_request_id)
         select u.company_id, $2::uuid, $3, $4::uuid, $5, $6, $7, 'self_service', u.id,
                e.first_name || ' ' || e.last_name, $8::uuid
         from app_user u join employee e on e.id = u.employee_id where u.id = $1::uuid",
    )
    .bind(user)
    .bind(id)
    .bind(entity)
    .bind(entity_id)
    .bind(field)
    .bind(old)
    .bind(new)
    .bind(request)
    .execute(c)
    .await
    .map(|_| ())
}

/// Puts `typed` for `field` of Employee `id` in their draft, against the value on record now. A
/// field already in the draft is updated; typing back what's on record takes it out. `Err` is
/// the refusal, with nothing written.
pub async fn propose(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    field: &str,
    typed: &str,
) -> sqlx::Result<Result<(), String>> {
    let v = typed.trim();
    // an upload goes through E4's own route (#112)
    let Some(f) = parse(field).filter(|f| !matches!(f, Field::Document(_))) else {
        return Ok(Err("That detail can't be changed here.".to_owned()));
    };
    if let Some(m) = problem(&f, v) {
        // clearing a contact's relationship is fine; every other field must have a value
        if !(v.is_empty() && matches!(f, Field::Contact(_, "relationship"))) {
            return Ok(Err(m.to_owned()));
        }
    }
    if !crate::employees::lock(c, id).await? {
        return Ok(Err(crate::NO_ONE.to_owned()));
    }
    let was: Option<String> = match f {
        Field::Personal(col) => Some(
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "select coalesce({col}::text, '') from employee where id::text = $1"
            )))
            .bind(id)
            .fetch_one(&mut *c)
            .await?,
        ),
        Field::Sensitive(col) => {
            let i = crate::SENSITIVE.iter().position(|(f, _)| *f == col);
            let values = crate::employees::sensitive_values(c, id).await?;
            i.map(|i| values[i].clone())
        }
        Field::Contact("new", _) => Some(String::new()),
        Field::Contact(cid, col) => {
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "select coalesce({col}::text, '') from emergency_contact
                 where employee_id::text = $1 and id::text = $2"
            )))
            .bind(id)
            .bind(cid)
            .fetch_optional(&mut *c)
            .await?
        }
        Field::Document(_) => None, // refused above
    };
    let Some(was) = was else {
        return Ok(Err(GONE.to_owned()));
    };
    let held: bool = sqlx::query_scalar(
        "select exists (select from change_request_item i join change_request r on r.id = i.request_id
                        where r.employee_id::text = $1 and r.status = 'pending'
                          and i.status = 'pending' and i.field = $2)",
    )
    .bind(id)
    .bind(field)
    .fetch_one(&mut *c)
    .await?;
    if held {
        return Ok(Err(
            "HR is already looking at a change to this. You can change it again once they decide."
                .to_owned(),
        ));
    }
    let draft: Option<String> = sqlx::query_scalar(
        "select id::text from change_request where employee_id::text = $1 and status = 'draft'",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await?;
    if v == was {
        // typing back what's on record takes the field out of the tray
        if let Some(r) = draft {
            let gone: Option<(String, Option<String>)> = sqlx::query_as(
                "delete from change_request_item where request_id = $1::uuid and field = $2
                 returning id::text, new_value",
            )
            .bind(&r)
            .bind(field)
            .fetch_optional(&mut *c)
            .await?;
            if let Some((item, was_proposed)) = gone {
                let e = ("change_request_item", item.as_str(), field);
                audit(c, user, id, e, (was_proposed.as_deref(), None), &r).await?;
            }
        }
        return Ok(Ok(()));
    }
    let request = match draft {
        Some(r) => r,
        None => {
            sqlx::query_scalar(
                "insert into change_request (company_id, employee_id, status)
                 select company_id, id, 'draft' from employee where id::text = $1 returning id::text",
            )
            .bind(id)
            .fetch_one(&mut *c)
            .await?
        }
    };
    let item: String = sqlx::query_scalar(
        "insert into change_request_item (company_id, request_id, field, old_value, new_value)
         select company_id, id, $2, nullif($3, ''), $4 from change_request where id = $1::uuid
         on conflict (request_id, field) do update
            set old_value = excluded.old_value, new_value = excluded.new_value
         returning id::text",
    )
    .bind(&request)
    .bind(field)
    .bind(&was)
    .bind(v)
    .fetch_one(&mut *c)
    .await?;
    let e = ("change_request_item", item.as_str(), field);
    audit(
        c,
        user,
        id,
        e,
        (
            Some(&was).filter(|w| !w.is_empty()).map(String::as_str),
            Some(v),
        ),
        &request,
    )
    .await
    .map(Ok)
}

/// Sends Employee `id`'s draft to HR: it becomes pending. Returns how many changes it holds.
pub async fn send(
    c: &mut PgConnection,
    user: &str,
    id: &str,
) -> sqlx::Result<Result<usize, String>> {
    if !crate::employees::lock(c, id).await? {
        return Ok(Err(crate::NO_ONE.to_owned()));
    }
    let draft: Option<(String, i64)> = sqlx::query_as(
        "select r.id::text, (select count(*) from change_request_item where request_id = r.id)
         from change_request r where r.employee_id::text = $1 and r.status = 'draft'",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await?;
    let Some((request, n @ 1..)) = draft else {
        return Ok(Err("There are no changes to send.".to_owned()));
    };
    sqlx::query(
        "update change_request set status = 'pending', submitted_at = now(), submitted_by = $2::uuid
         where id = $1::uuid",
    )
    .bind(&request)
    .bind(user)
    .execute(&mut *c)
    .await?;
    let e = ("change_request", request.as_str(), "status");
    audit(c, user, id, e, (Some("draft"), Some("pending")), &request).await?;
    let fields: Vec<String> =
        sqlx::query_scalar("select field from change_request_item where request_id = $1::uuid")
            .bind(&request)
            .fetch_all(&mut *c)
            .await?;
    crate::ask::store::clear(c, user, id, &fields, &request).await?;
    Ok(Ok(n as usize))
}

/// Employee `id`'s tray: what's in their draft and what HR has yet to decide.
pub async fn mine(c: &mut PgConnection, id: &str) -> sqlx::Result<Changes> {
    let draft: Vec<(String, Option<String>)> = sqlx::query_as(
        "select i.field, i.new_value from change_request_item i
         join change_request r on r.id = i.request_id
         where r.employee_id::text = $1 and r.status = 'draft' order by i.field",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    let pending: Vec<(String, Option<String>, Option<String>, String)> = sqlx::query_as(
        "select i.field, i.old_value,
                case when i.field like 'document:%'
                     then (i.new_value::jsonb->>'kind') || ' · ' || (i.new_value::jsonb->>'filename')
                     else i.new_value end,
                (r.submitted_at at time zone co.time_zone)::date::text
         from change_request_item i
         join change_request r on r.id = i.request_id
         join company co on co.id = r.company_id
         where r.employee_id::text = $1 and r.status = 'pending' and i.status = 'pending'
         order by r.submitted_at, i.field",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    // the last decision on each field, for a fortnight; the Employee sees it until it ages out
    // shortcut: no "seen" state, so a decision stays on its field for 14 days
    let decided = sqlx::query_as(
        "select distinct on (i.field) i.field, i.status::text, i.decline_note,
                (i.decided_at at time zone co.time_zone)::date::text
         from change_request_item i
         join change_request r on r.id = i.request_id
         join company co on co.id = r.company_id
         where r.employee_id::text = $1 and i.status in ('approved', 'declined')
           and i.decided_at > now() - interval '14 days'
         order by i.field, i.decided_at desc",
    )
    .bind(id)
    .fetch_all(&mut *c)
    .await?;
    let (date_format, hr): (String, Option<String>) = sqlx::query_as(
        "select co.date_format,
                (select e.first_name from app_user u join employee e on e.id = u.employee_id
                 where u.role = 'hr_admin' and u.disabled_at is null order by u.created_at limit 1)
         from company co",
    )
    .fetch_one(&mut *c)
    .await?;
    // Bank and ID stay masked for the Employee too, once typed (#111)
    let draft = draft
        .into_iter()
        .map(|(f, new)| {
            let new = hide(&f, new);
            (f, new)
        })
        .collect();
    let pending = pending
        .into_iter()
        .map(|(f, was, new, on)| {
            let (was, new) = (hide(&f, was), hide(&f, new));
            (f, was, new, on)
        })
        .collect();
    let returned = crate::documents::returned(&mut *c, id).await?;
    let asked = crate::ask::store::open(c, id, &date_format).await?;
    Ok(Changes {
        asked,
        returned,
        draft,
        pending,
        decided,
        date_format,
        hr,
    })
}
