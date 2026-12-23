//! S7 approvals (#108): HR approves or declines one proposed change at a time, or undoes the
//! decision. Approving writes the value and its Field history row in the same transaction.
//! Server only.
// A Proposed change is stale when the record no longer holds the value it was made against
// (#110): approving it is refused unless HR approves anyway, which marks the history row
// `overwrote_newer`.

use crate::authorize::{Action, Target, actor, authorize};
use crate::format::date;
use crate::inbox::Approval;
use crate::tray::{Field, parse};
use sqlx::PgConnection;

const DECIDED: &str = "This was decided already. Reload to see the inbox now.";
const CHANGED: &str = "This changed since you approved it, so it can't be undone.";
const NOT_HERE: &str = "That detail can't be decided here yet.";
const STALE: &str =
    "This changed on the record after it was sent. Reload to see the value there now.";
const REMOVED: &str = "That contact was removed. Nothing was changed.";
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
    if crate::tray::PERSONAL.contains(&field)
        || crate::phone::BANK.iter().any(|(f, _)| *f == field)
        || field.starts_with("document:")
    {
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
    // a Change request of several Proposed changes is one item (S12), so count requests; an
    // archived Employee's can't be decided any more
    sqlx::query_scalar(
        "select count(distinct r.id) from change_request_item i join change_request r on r.id = i.request_id
         join employee e on e.id = r.employee_id
         where r.status = 'pending' and i.status = 'pending' and e.delete_after is null",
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
             where r.status = 'pending' and i.status = 'pending' and e.delete_after is null
             order by r.submitted_at, i.field",
    )
    .fetch_all(&mut *c)
    .await?;
    let changes: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.4.as_str(),
                r.1.as_str(),
                r.2.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    let conflicts = stale(c, &changes).await?;
    let ids: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    let uploads = uploads(c, &ids).await?;
    let of = |request: &str| rows.iter().filter(|r| r.12 == request).count();
    let counts: Vec<usize> = rows.iter().map(|r| of(&r.12)).collect();
    let mut seen = std::collections::HashSet::new();
    Ok(Some(
        rows.into_iter()
            .zip(counts)
            .zip(conflicts)
            .zip(uploads)
            // a request of several: its first change stands for it
            .filter(|(((r, n), _), _)| *n == 1 || seen.insert(r.12.clone()))
            .map(
                |(
                    (
                        (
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
                        ),
                        conflict,
                    ),
                    up,
                )| {
                    let file = up.as_ref().map(|u| (id.clone(), u.3, u.4));
                    // an upload opens S12, to check it beside its file (#112)
                    let id = if count > 1 || up.is_some() {
                        request
                    } else {
                        id
                    };
                    let sensitive = matches!(parse(&field), Some(Field::Sensitive(_)));
                    let shown = |v: Option<String>| {
                        crate::tray::hide(&field, v).map(|v| crate::phone::shown(&field, &v, &fmt))
                    };
                    let now = |v: String| {
                        shown(Some(v).filter(|v| !v.is_empty())).unwrap_or_else(|| "not set".into())
                    };
                    Approval {
                        id,
                        count,
                        sensitive,
                        conflict: conflict.map(|(who, v)| (who, now(v))),
                        employee,
                        who,
                        first,
                        title,
                        label: up.as_ref().map_or_else(|| named(&field), |u| u.0.clone()),
                        was: shown(was),
                        new: match &up {
                            Some(u) => Some(upload_shown(u, &fmt)),
                            None => shown(new),
                        },
                        file,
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
    overwrote_newer: bool,
) -> sqlx::Result<()> {
    // TRD §4: Bank and ID values never reach `field_change`, only that they changed
    let some = |v: &str| (!v.is_empty() && entity != "employee_sensitive").then(|| v.to_owned());
    sqlx::query(
        "insert into field_change (company_id, employee_id, entity, entity_id, field, old_value,
                                   new_value, source, changed_by, approved_by, changed_by_name,
                                   approved_by_name, change_request_id, overwrote_newer)
         select r.company_id, r.employee_id, $3, $4::uuid, $5, $6, $7,
                case when $8 then 'manual' else 'self_service' end::change_source,
                case when $8 then au.id else r.submitted_by end,
                case when $8 then null else au.id end,
                case when $8 then ae.first_name || ' ' || ae.last_name
                     else se.first_name || ' ' || se.last_name end,
                case when $8 then null else ae.first_name || ' ' || ae.last_name end, r.id, $9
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
    .bind(overwrote_newer)
    .execute(c)
    .await
    .map(|_| ())
}

/// The history row's entity, entity id and field for `f` on Employee `id`'s record.
fn entity<'a>(id: &'a str, f: Field<'a>) -> (&'static str, &'a str, &'static str) {
    match f {
        Field::Personal(col) => ("employee", id, col),
        Field::Sensitive(col) => ("employee_sensitive", id, col),
        Field::Contact(cid, col) => ("emergency_contact", cid, col),
        Field::Document(doc) => ("document", doc, "filename"),
    }
}

/// What `f` holds on Employee `id`'s record now ("" when unset); None when the contact is gone.
async fn current(c: &mut PgConnection, id: &str, f: Field<'_>) -> sqlx::Result<Option<String>> {
    match f {
        Field::Personal(col) => sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "select coalesce({col}::text, '') from employee where id::text = $1"
        )))
        .bind(id)
        .fetch_one(c)
        .await
        .map(Some),
        Field::Sensitive(col) => {
            let i = crate::SENSITIVE.iter().position(|(f, _)| *f == col);
            let values = crate::employees::sensitive_values(c, id).await?;
            Ok(i.map(|i| values[i].clone()))
        }
        // an upload is never stale: nothing on the record held it before
        Field::Document(_) => Ok(Some(String::new())),
        Field::Contact(cid, col) => {
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "select coalesce({col}::text, '') from emergency_contact
                 where employee_id::text = $1 and id::text = $2"
            )))
            .bind(id)
            .bind(cid)
            .fetch_optional(c)
            .await
        }
    }
}

/// For each Proposed change (Employee, field, the value it was made against) whose record no longer
/// holds that value: who changed it last and what it holds now. None when it still does.
async fn stale(
    c: &mut PgConnection,
    changes: &[(&str, &str, &str)],
) -> sqlx::Result<Vec<Option<(String, String)>>> {
    let (mut at, mut employees, mut olds) = (Vec::new(), Vec::new(), Vec::new());
    let (mut entities, mut ids, mut cols) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (employee, field, old)) in changes.iter().enumerate() {
        let Some(f) = parse(field) else { continue };
        // an upload is never stale: nothing on the record held it before
        if matches!(f, Field::Document(_)) {
            continue;
        }
        let (entity, id, col) = entity(employee, f);
        at.push(i as i32);
        employees.push(*employee);
        olds.push(*old);
        entities.push(entity);
        ids.push(id);
        cols.push(col);
    }
    // a contact that is gone holds nothing to compare, so its `now` is null
    let rows: Vec<(i32, Option<String>, String)> = sqlx::query_as(
        "select w.at, h.who, v.now
         from unnest($1::int[], $2::text[]::uuid[], $3::text[], $4::text[], $5::text[], $6::text[])
              w (at, employee, old, entity, id, col)
         left join employee e on w.entity = 'employee' and e.id = w.employee
         left join employee_sensitive s on w.entity = 'employee_sensitive' and s.employee_id = w.employee
         left join emergency_contact k on w.entity = 'emergency_contact' and k.employee_id = w.employee
                                       and k.id::text = w.id
         cross join lateral (select case w.entity
             when 'employee' then coalesce(to_jsonb(e) ->> w.col, '')
             when 'employee_sensitive' then coalesce(to_jsonb(s) ->> w.col, '')
             else case when k.id is not null then coalesce(to_jsonb(k) ->> w.col, '') end end as now) v
         left join lateral (select coalesce(f.approved_by_name, f.changed_by_name) as who
                            from field_change f
                            where f.employee_id = w.employee and f.entity = w.entity
                              and f.entity_id::text = w.id and f.field = w.col
                            order by f.id desc limit 1) h on true
         where v.now <> w.old",
    )
    .bind(at)
    .bind(employees)
    .bind(olds)
    .bind(entities)
    .bind(ids)
    .bind(cols)
    .fetch_all(c)
    .await?;
    let mut out = vec![None; changes.len()];
    for (at, who, now) in rows {
        // an import, or a change before Field history began, leaves no name
        out[at as usize] = Some((who.unwrap_or_else(|| "Someone".to_owned()), now));
    }
    Ok(out)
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
    // an approval: (the value the Proposed change was made against, whether HR approves anyway)
    against: Option<(&str, bool)>,
) -> sqlx::Result<Result<(), &'static str>> {
    let undo = expect.is_some();
    let Some(f) = parse(field) else {
        return Ok(Err(NOT_HERE));
    };
    if let Field::Document(doc) = f {
        return write_document(c, user, request, doc, value, undo).await;
    }
    let Some(was) = current(c, id, f).await? else {
        return Ok(Err(REMOVED));
    };
    if expect.is_some_and(|e| e != was) {
        return Ok(Err(CHANGED));
    }
    let overwrote = against.is_some_and(|(old, _)| old != was);
    if overwrote && against.is_some_and(|(_, anyway)| !anyway) {
        return Ok(Err(STALE));
    }
    match f {
        Field::Personal(col) => {
            let ty = match col {
                "date_of_birth" => "date",
                "personal_email" => "citext",
                _ => "text",
            };
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "update employee set {col} = nullif($2, '')::{ty} where id::text = $1"
            )))
            .bind(id)
            .bind(value)
            .execute(&mut *c)
            .await?;
        }
        // the same write as S9's Edit bank and ID
        Field::Sensitive(col) => {
            let mut values = crate::employees::sensitive_values(c, id).await?;
            if let Some(i) = crate::SENSITIVE.iter().position(|(f, _)| *f == col) {
                values[i] = value.to_owned();
            }
            crate::employees::put_sensitive(c, id, &values).await?;
        }
        Field::Document(_) => return Ok(Err(NOT_HERE)), // written by write_document
        Field::Contact(cid, col) => {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "update emergency_contact set {col} = nullif($3, '') where employee_id::text = $1 and id::text = $2"
            )))
            .bind(id)
            .bind(cid)
            .bind(value)
            .execute(&mut *c)
            .await?;
        }
    }
    sqlx::query("update employee set version = version + 1 where id::text = $1")
        .bind(id)
        .execute(&mut *c)
        .await?;
    history(
        c,
        user,
        request,
        entity(id, f),
        (&was, value),
        undo,
        overwrote,
    )
    .await
    .map(Ok)
}

/// Approves an upload (#112): adds the Document its Proposed change holds (`value`, as JSON),
/// uploaded by the Employee who sent it, with its Field history. With `undo` it takes the
/// Document off the record again; the file stays, as the upload is pending once more.
async fn write_document(
    c: &mut PgConnection,
    user: &str,
    request: &str,
    doc: &str,
    value: &str,
    undo: bool,
) -> sqlx::Result<Result<(), &'static str>> {
    if undo {
        let gone: Option<String> =
            sqlx::query_scalar("delete from document where id::text = $1 returning filename")
                .bind(doc)
                .fetch_optional(&mut *c)
                .await?;
        let Some(name) = gone else {
            return Ok(Err(CHANGED));
        };
        let e = ("document", doc, "filename");
        return history(c, user, request, e, (&name, ""), true, false)
            .await
            .map(Ok);
    }
    let added: Option<(String, String, Option<String>)> = sqlx::query_as(
        "insert into document (id, company_id, employee_id, kind_id, filename, mime_type, size_bytes,
                               storage_key, expires_on, uploaded_by)
         select $1::uuid, r.company_id, r.employee_id, (v->>'kind_id')::uuid, v->>'filename',
                v->>'mime', (v->>'size')::int, v->>'key', (v->>'expires_on')::date, r.submitted_by
         from change_request r, (select $2::jsonb as v) j where r.id::text = $3
         returning (select name from document_kind k where k.id = kind_id), filename,
                   expires_on::text",
    )
    .bind(doc)
    .bind(value)
    .bind(request)
    .fetch_optional(&mut *c)
    .await?;
    let Some((kind, filename, expires)) = added else {
        return Ok(Err(NOT_HERE));
    };
    for (field, v) in [
        ("kind", Some(kind)),
        ("filename", Some(filename)),
        ("expires_on", expires),
    ] {
        if let Some(v) = v {
            history(
                c,
                user,
                request,
                ("document", doc, field),
                ("", &v),
                false,
                false,
            )
            .await?;
        }
    }
    Ok(Ok(()))
}

/// An upload's kind, filename, expiry date, whether it is an image to preview, and whether its
/// kind is sensitive.
type Upload = (String, String, Option<String>, bool, bool);

/// Uploads as S7 and S12 show them (#112), one per Proposed change in `items`: None for any other
/// kind.
async fn uploads(c: &mut PgConnection, items: &[&str]) -> sqlx::Result<Vec<Option<Upload>>> {
    type Row = (String, String, String, Option<String>, bool, bool);
    let rows: Vec<Row> = sqlx::query_as(
        "select id::text, new_value::jsonb->>'kind', new_value::jsonb->>'filename',
                new_value::jsonb->>'expires_on',
                new_value::jsonb->>'mime' in ('image/jpeg', 'image/png', 'image/webp'),
                (new_value::jsonb->>'sensitive')::bool
         from change_request_item where id::text = any($1) and field like 'document:%'",
    )
    .bind(items)
    .fetch_all(c)
    .await?;
    let mut found: std::collections::HashMap<String, Upload> = rows
        .into_iter()
        .map(|(id, kind, filename, expires, image, sensitive)| {
            (id, (kind, filename, expires, image, sensitive))
        })
        .collect();
    Ok(items.iter().map(|i| found.remove(*i)).collect())
}

/// An upload's value as shown: its filename, and its expiry date in the Company's format.
fn upload_shown((_, filename, expires, ..): &Upload, fmt: &str) -> String {
    match expires {
        Some(d) => format!("{filename}, expires {}", date(d, fmt)),
        None => filename.clone(),
    }
}

/// HR's decision on one proposed change: `verdict` is "approve", "decline" (with a `note` the
/// Employee sees) or "undo" (puts a decision back to pending, and the old value back on the
/// record). A stale change is approved only `anyway`. `Ok((what happened, whether it can be
/// undone))`, or `Err` with the refusal, in which case nothing was written. None for anyone
/// who may not decide changes.
pub async fn decide(
    c: &mut PgConnection,
    user: &str,
    item: &str,
    verdict: &str,
    note: &str,
    anyway: bool,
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
            let against = Some((old.as_str(), anyway));
            if let Err(m) = write(c, user, &request, (&id, &field), &new, None, against).await? {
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
        ("undo", "declined") if matches!(parse(&field), Some(Field::Document(_))) => {
            return Ok(Some(Err(
                "Its file was deleted when it was returned, so this can't be undone.".to_owned(),
            )));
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
            // back to what the approval replaced: a newer value than `old` when it was approved anyway
            let back = match parse(&field) {
                // Bank and ID history holds no values (TRD §4), so only `old` can be put back
                Some(f @ Field::Sensitive(_)) if status == "approved" => {
                    let (e, eid, col) = entity(&id, f);
                    let anyway: bool = sqlx::query_scalar(
                        "select coalesce(bool_or(overwrote_newer), false) from field_change
                         where change_request_id::text = $1 and entity = $2 and entity_id::text = $3
                           and field = $4 and approved_by is not null",
                    )
                    .bind(&request)
                    .bind(e)
                    .bind(eid)
                    .bind(col)
                    .fetch_one(&mut *c)
                    .await?;
                    if anyway {
                        return Ok(Some(Err(
                            "This replaced a newer value, so it can't be undone.".to_owned(),
                        )));
                    }
                    None
                }
                Some(f) if status == "approved" => {
                    let (e, eid, col) = entity(&id, f);
                    sqlx::query_scalar::<_, Option<String>>(
                        "select old_value from field_change where change_request_id::text = $1
                           and entity = $2 and entity_id::text = $3 and field = $4
                           and approved_by is not null
                         order by id desc limit 1",
                    )
                    .bind(&request)
                    .bind(e)
                    .bind(eid)
                    .bind(col)
                    .fetch_optional(&mut *c)
                    .await?
                    .map(Option::unwrap_or_default)
                }
                _ => None,
            }
            .unwrap_or_else(|| old.clone());
            if status == "approved"
                && let Err(m) =
                    write(c, user, &request, (&id, &field), &back, Some(&new), None).await?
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
    let changes: Vec<_> = items
        .iter()
        .map(|i| {
            (
                employee.as_str(),
                i.1.as_str(),
                i.2.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    let conflicts = stale(c, &changes).await?;
    let ids: Vec<&str> = items.iter().map(|i| i.0.as_str()).collect();
    let uploads = uploads(c, &ids).await?;
    let missing = crate::employees::missing(c, &employee)
        .await?
        .unwrap_or_default();
    let asked = sqlx::query_scalar(
        "select field from ask where employee_id::text = $1 and done_at is null",
    )
    .bind(&employee)
    .fetch_all(&mut *c)
    .await?;
    let shown = |f: &str, v: Option<String>| {
        crate::tray::hide(f, v.filter(|v| !v.is_empty())).map(|v| crate::phone::shown(f, &v, &fmt))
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
            .zip(conflicts)
            .zip(uploads)
            .map(
                |(((id, field, was, new, status, note), conflict), up)| Proposed {
                    // the file shows while the upload waits; once decided it's a Document, or deleted
                    file: up
                        .as_ref()
                        .filter(|_| status == "pending")
                        .map(|u| (id.clone(), u.3, u.4)),
                    conflict: conflict.filter(|_| status == "pending").map(|(who, now)| {
                        (
                            who,
                            shown(&field, Some(now)).unwrap_or_else(|| "not set".into()),
                        )
                    }),
                    id,
                    sensitive: matches!(parse(&field), Some(Field::Sensitive(_))),
                    contact: field.starts_with("contact:"),
                    label: up
                        .as_ref()
                        .map_or_else(|| crate::phone::label(&field).to_owned(), |u| u.0.clone()),
                    was: shown(&field, was),
                    new: match &up {
                        Some(u) => Some(upload_shown(u, &fmt)),
                        None => shown(&field, new),
                    },
                    status,
                    note,
                },
            )
            .collect(),
        missing,
        asked,
    })))
}

/// S12 (#109): HR's decision on a whole Change request. Every pending Proposed change is
/// approved, except those in `declined` (item, note the Employee sees), in one transaction; a
/// stale one only when it is in `anyway`. `Err` is the refusal, with nothing written. None for
/// anyone who may not decide changes.
pub async fn decide_request(
    c: &mut PgConnection,
    user: &str,
    request: &str,
    declined: &[(String, String)],
    anyway: &[String],
) -> sqlx::Result<Option<Result<Decided, String>>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    // (item, field, new value, employee, first name, old value)
    type Row = (
        String,
        String,
        Option<String>,
        String,
        String,
        Option<String>,
    );
    let items: Vec<Row> = sqlx::query_as(
        "select i.id::text, i.field, i.new_value, r.employee_id::text, e.first_name, i.old_value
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
    let Some((_, _, _, id, first, _)) = items.first().cloned() else {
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
    for (item, field, new, _, _, old) in &items {
        match declined.iter().find(|(d, _)| d == item) {
            Some((_, note)) => set(&mut tx, user, item, "declined", Some(note.trim())).await?,
            None => {
                let value = new.as_deref().unwrap_or_default();
                let against = Some((old.as_deref().unwrap_or_default(), anyway.contains(item)));
                if let Err(m) =
                    write(&mut tx, user, request, (&id, field), value, None, against).await?
                {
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

/// Reveal (TRD §4) of a sent Proposed change to Bank and ID (#111): logs that `user` viewed it,
/// in the caller's transaction, then returns the proposed value. None, logging nothing, for
/// anyone who may not decide changes or reveal the Employee's Bank and ID, or for any other item.
pub async fn reveal(c: &mut PgConnection, user: &str, item: &str) -> sqlx::Result<Option<String>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    let found: Option<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "select i.field, r.employee_id::text, e.manager_id::text, i.new_value
         from change_request_item i join change_request r on r.id = i.request_id
         join employee e on e.id = r.employee_id
         where i.id::text = $1 and r.status <> 'draft' and e.delete_after is null",
    )
    .bind(item)
    .fetch_optional(&mut *c)
    .await?;
    let Some((field, id, manager_id, Some(value))) = found else {
        return Ok(None);
    };
    let Some(Field::Sensitive(col)) = parse(&field) else {
        return Ok(None);
    };
    let me = actor(c, user).await?;
    if authorize(
        &me,
        Action::RevealSensitive,
        &crate::employee_target(&id, manager_id)?,
    )
    .is_err()
    {
        return Ok(None);
    }
    crate::employees::log_view(c, user, &id, col).await?;
    Ok(Some(value))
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
    .execute(&mut *c)
    .await?;
    notify(c, item, status, note).await
}

/// E5 (#113): tells whoever sent `item` that HR decided it, in the decision's transaction; an
/// undo takes that Notification back.
async fn notify(
    c: &mut PgConnection,
    item: &str,
    status: &str,
    note: Option<&str>,
) -> sqlx::Result<()> {
    if status == "pending" {
        return sqlx::query(
            "delete from notification where subject_type = 'change_request_item' and subject_id::text = $1",
        )
        .bind(item)
        .execute(c)
        .await
        .map(|_| ());
    }
    let field: String =
        sqlx::query_scalar("select field from change_request_item where id::text = $1")
            .bind(item)
            .fetch_one(&mut *c)
            .await?;
    let what = match uploads(c, &[item]).await?.pop().flatten() {
        Some(u) => u.0,
        None => crate::phone::label(&field).to_owned(),
    };
    let body = match note {
        Some(n) => format!("{what} declined: {n}"),
        None => format!("{what} approved."),
    };
    sqlx::query(
        "insert into notification (company_id, user_id, kind, subject_type, subject_id, body)
         select r.company_id, r.submitted_by, 'change_' || $2, 'change_request_item', i.id, $3
         from change_request_item i join change_request r on r.id = i.request_id
         where i.id::text = $1 and r.submitted_by is not null",
    )
    .bind(item)
    .bind(status)
    .bind(body)
    .execute(c)
    .await
    .map(|_| ())
}
