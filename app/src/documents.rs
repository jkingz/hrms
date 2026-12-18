//! S9 Documents (#73, TRD §12): what an upload may be, and the rows behind upload, the list
//! and download. The bytes go through the server's routes and file store, never Postgres.

use crate::authorize::{self, Action};
use crate::employees::{history, log_view};
use crate::{Doc, Expiring, format};
use sqlx::PgConnection;

/// The largest upload, in bytes (TRD §12).
pub const MAX: usize = 10 * 1024 * 1024;

/// The type of an upload, read from its first bytes, never its name or the browser's claim:
/// PDF, JPEG, PNG, WebP or HEIC, else None.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    let at = |i: usize, s: &[u8]| b.get(i..i + s.len()) == Some(s);
    if at(0, b"%PDF-") {
        Some("application/pdf")
    } else if at(0, &[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if at(0, b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some("image/webp")
    } else if at(4, b"ftyp")
        && [b"heic", b"heix", b"heim", b"heis", b"mif1", b"msf1"]
            .iter()
            .any(|brand| at(8, *brand))
    {
        Some("image/heic")
    } else {
        None
    }
}

/// An uploaded file's name as shown: without any folder, control characters or more than
/// 255 characters. Display only; the file is stored under a random key.
pub fn display_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = base.chars().filter(|c| !c.is_control()).take(255).collect();
    match name.trim() {
        "" => "document".to_owned(),
        n => n.to_owned(),
    }
}

/// A name safe inside a `Content-Disposition` header: anything but letters, digits, space,
/// dot, dash and underscore becomes `_`, so no quote or line break reaches the header.
pub fn header_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " ._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Whether `user` may take `action` on the current Employee `id`.
async fn may(c: &mut PgConnection, user: &str, id: &str, action: Action) -> sqlx::Result<bool> {
    let me = authorize::actor(c, user).await?;
    let manager: Option<Option<String>> = sqlx::query_scalar(
        "select manager_id::text from employee where id::text = $1 and delete_after is null",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await?;
    let Some(manager) = manager else {
        return Ok(false);
    };
    Ok(authorize::authorize(&me, action, &crate::employee_target(id, manager)?).is_ok())
}

/// The active Document kinds an upload picks from, each (id, name), for whoever may upload
/// (`UploadDocument`); None for anyone else.
pub async fn kinds(
    c: &mut PgConnection,
    user: &str,
    id: &str,
) -> sqlx::Result<Option<Vec<(String, String)>>> {
    if !may(c, user, id, Action::UploadDocument).await? {
        return Ok(None);
    }
    sqlx::query_as(
        "select id::text, name from document_kind where archived_at is null order by lower(name)",
    )
    .fetch_all(c)
    .await
    .map(Some)
}

/// One Employee's Documents, newest first, for whoever may see them (`ViewDocuments`); a
/// sensitive kind's only for whoever may reveal it (`RevealSensitive`). None for anyone else.
pub async fn list(c: &mut PgConnection, user: &str, id: &str) -> sqlx::Result<Option<Vec<Doc>>> {
    if !crate::may_read(c, user, id, Action::ViewDocuments).await? {
        return Ok(None);
    }
    let sensitive = crate::may_read(c, user, id, Action::RevealSensitive).await?;
    let date_format: String = sqlx::query_scalar("select date_format from company")
        .fetch_one(&mut *c)
        .await?;
    type Row = (String, String, bool, String, Option<String>, String, String);
    let rows: Vec<Row> = sqlx::query_as(
        "select d.id::text, k.name, k.sensitive, d.filename, d.expires_on::text,
                coalesce(e.first_name || ' ' || e.last_name, ''), d.uploaded_at::date::text
         from document d join document_kind k on k.id = d.kind_id
         left join app_user u on u.id = d.uploaded_by
         left join employee e on e.id = u.employee_id
         where d.employee_id::text = $1 and ($2 or not k.sensitive)
         order by d.uploaded_at desc, d.id",
    )
    .bind(id)
    .bind(sensitive)
    .fetch_all(c)
    .await?;
    Ok(Some(
        rows.into_iter()
            .map(|(id, kind, sensitive, filename, expires, by, on)| Doc {
                id,
                kind,
                sensitive,
                filename,
                expires: expires.map(|d| format::date(&d, &date_format)),
                uploaded: format!("Uploaded by {by}, {}", format::date(&on, &date_format)),
            })
            .collect(),
    ))
}

/// Current Employees' Documents expiring within 30 days in the Company's time zone, soonest
/// first (#207); None unless `user` is HR. An archived Employee's give none.
// shortcut: an expired Document drops off the list; keep it there if HR asks to chase renewals
pub async fn expiring(c: &mut PgConnection, user: &str) -> sqlx::Result<Option<Vec<Expiring>>> {
    let me = authorize::actor(c, user).await?;
    if authorize::authorize(&me, Action::UploadDocument, &authorize::Target::Company).is_err() {
        return Ok(None);
    }
    type Row = (String, String, String, String, String, String, i32, String);
    let rows: Vec<Row> = sqlx::query_as(
        "select d.id::text, e.id::text, e.first_name || ' ' || e.last_name, k.name, d.filename,
                d.expires_on::text, d.expires_on - (now() at time zone co.time_zone)::date, co.date_format
         from document d join employee e on e.id = d.employee_id
         join document_kind k on k.id = d.kind_id join company co on co.id = d.company_id
         where e.delete_after is null
           and d.expires_on - (now() at time zone co.time_zone)::date between 0 and 30
         order by d.expires_on, 3, 4, d.id",
    )
    .fetch_all(c)
    .await?;
    Ok(Some(
        rows.into_iter()
            .map(
                |(id, employee_id, who, kind, filename, on, days_left, f)| Expiring {
                    id,
                    employee_id,
                    who,
                    kind,
                    filename,
                    on: format::date(&on, &f),
                    days_left,
                },
            )
            .collect(),
    ))
}

/// Records an upload already stored under `key`, with its Field history, for `UploadDocument`.
/// A refusal is one word the upload form turns into a message ("kind", "date", "denied"), or
/// "twice" for the same file sent again within a minute, which the form shows as saved. Either
/// way nothing is written, and the caller deletes the stored bytes.
#[expect(clippy::too_many_arguments, reason = "one per document column")]
pub async fn add(
    c: &mut PgConnection,
    user: &str,
    id: &str,
    kind: &str,
    expires: &str,
    filename: &str,
    mime: &str,
    size: i32,
    key: &str,
) -> sqlx::Result<Result<(), &'static str>> {
    let found: Option<String> = sqlx::query_scalar(
        "select date_format from employee, company
         where employee.id::text = $1 and delete_after is null for update of employee",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await?;
    let Some(date_format) = found else {
        return Ok(Err("denied"));
    };
    if !may(c, user, id, Action::UploadDocument).await? {
        return Ok(Err("denied"));
    }
    let kind: Option<(String, String)> = sqlx::query_as(
        "select id::text, name from document_kind where id::text = $1 and archived_at is null",
    )
    .bind(kind)
    .fetch_optional(&mut *c)
    .await?;
    let Some((kind_id, kind_name)) = kind else {
        return Ok(Err("kind"));
    };
    let expires = match expires.trim() {
        "" => None,
        typed => match format::parse_date(typed, &date_format) {
            Some(d) => Some(d),
            None => return Ok(Err("date")),
        },
    };
    // the same file sent twice (a double click before the page hydrates) is kept once
    let twice: bool = sqlx::query_scalar(
        "select exists (select from document where employee_id::text = $1 and kind_id = $2::uuid
            and filename = $3 and size_bytes = $4 and uploaded_by = $5::uuid
            and uploaded_at > now() - interval '1 minute')",
    )
    .bind(id)
    .bind(&kind_id)
    .bind(filename)
    .bind(size)
    .bind(user)
    .fetch_one(&mut *c)
    .await?;
    if twice {
        return Ok(Err("twice"));
    }
    let doc: String = sqlx::query_scalar(
        "insert into document (company_id, employee_id, kind_id, filename, mime_type, size_bytes,
                               storage_key, expires_on, uploaded_by)
         select company_id, id, $2::uuid, $3, $4, $5, $6, $7::date, $8::uuid
         from employee where id::text = $1
         returning id::text",
    )
    .bind(id)
    .bind(&kind_id)
    .bind(filename)
    .bind(mime)
    .bind(size)
    .bind(key)
    .bind(&expires)
    .bind(user)
    .fetch_one(&mut *c)
    .await?;
    let mut rows = vec![
        (
            "document",
            doc.clone(),
            "kind",
            None,
            Some(kind_name),
            false,
        ),
        (
            "document",
            doc.clone(),
            "filename",
            None,
            Some(filename.to_owned()),
            false,
        ),
    ];
    if let Some(d) = expires {
        rows.push(("document", doc, "expires_on", None, Some(d), false));
    }
    history(c, user, id, rows).await.map(Ok)
}

/// E4 (#112): the active Document kinds an Employee may send to HR, each (id, name), for the
/// signed-in User's own record (`ProposeDocument`); None for anyone who may not.
pub async fn own_kinds(
    c: &mut PgConnection,
    user: &str,
) -> sqlx::Result<Option<Vec<(String, String)>>> {
    let me = authorize::actor(c, user).await?;
    let own = authorize::Target::Employee {
        id: me.employee_id,
        manager_id: None,
    };
    if authorize::authorize(&me, Action::ProposeDocument, &own).is_err() {
        return Ok(None);
    }
    sqlx::query_as(
        "select id::text, name from document_kind where archived_at is null order by lower(name)",
    )
    .fetch_all(c)
    .await
    .map(Some)
}

/// E4 (#112): sends an upload already stored under `key` to HR as its own pending Change
/// request of one Proposed change, `document:<the Document's id once approved>`. Its new value
/// holds what the Employee typed and the stored file, as JSON. A refusal is one word, as
/// `add`'s; either way nothing is written, and the caller deletes the stored bytes.
#[expect(clippy::too_many_arguments, reason = "one per document column")]
pub async fn propose(
    c: &mut PgConnection,
    user: &str,
    kind: &str,
    expires: &str,
    filename: &str,
    mime: &str,
    size: i32,
    key: &str,
) -> sqlx::Result<Result<(), &'static str>> {
    let me = authorize::actor(c, user).await?;
    let id = me.employee_id.to_string();
    let own = authorize::Target::Employee {
        id: me.employee_id,
        manager_id: None,
    };
    if authorize::authorize(&me, Action::ProposeDocument, &own).is_err()
        || !crate::employees::lock(c, &id).await?
    {
        return Ok(Err("denied"));
    }
    let kind: Option<(String, String, bool)> = sqlx::query_as(
        "select id::text, name, sensitive from document_kind where id::text = $1 and archived_at is null",
    )
    .bind(kind)
    .fetch_optional(&mut *c)
    .await?;
    let Some((kind_id, kind_name, sensitive)) = kind else {
        return Ok(Err("kind"));
    };
    // a phone's date input sends ISO, whatever the Company's format
    let expires = match expires.trim() {
        "" => None,
        typed => match format::parse_date(typed, "YYYY-MM-DD") {
            Some(d) => Some(d),
            None => return Ok(Err("date")),
        },
    };
    // the same file sent twice (a double click before the page hydrates) is kept once
    let twice: bool = sqlx::query_scalar(
        "select exists (select from change_request_item i join change_request r on r.id = i.request_id
            where r.employee_id::text = $1 and i.field like 'document:%' and i.status = 'pending'
              and i.new_value::jsonb->>'filename' = $2 and (i.new_value::jsonb->>'size')::int = $3
              and r.submitted_at > now() - interval '1 minute')",
    )
    .bind(&id)
    .bind(filename)
    .bind(size)
    .fetch_one(&mut *c)
    .await?;
    if twice {
        return Ok(Err("twice"));
    }
    let request: String = sqlx::query_scalar(
        "insert into change_request (company_id, employee_id, status, submitted_at, submitted_by)
         select company_id, id, 'pending', now(), $2::uuid from employee where id::text = $1
         returning id::text",
    )
    .bind(&id)
    .bind(user)
    .fetch_one(&mut *c)
    .await?;
    let (item, field): (String, String) = sqlx::query_as(
        "insert into change_request_item (company_id, request_id, field, new_value)
         select company_id, id, 'document:' || gen_random_uuid(),
                jsonb_build_object('kind_id', $2::text, 'kind', $3::text, 'sensitive', $4::bool,
                                   'expires_on', $5::text, 'filename', $6::text, 'mime', $7::text,
                                   'size', $8::int, 'key', $9::text)::text
         from change_request where id = $1::uuid
         returning id::text, field",
    )
    .bind(&request)
    .bind(&kind_id)
    .bind(&kind_name)
    .bind(sensitive)
    .bind(&expires)
    .bind(filename)
    .bind(mime)
    .bind(size)
    .bind(key)
    .fetch_one(&mut *c)
    .await?;
    let shown = format!("{kind_name} · {filename}");
    let e = ("change_request_item", item.as_str(), field.as_str());
    crate::tray::audit(c, user, &id, e, (None, Some(&shown)), &request).await?;
    let e = ("change_request", request.as_str(), "status");
    crate::tray::audit(c, user, &id, e, (None, Some("pending")), &request).await?;
    let asked = [format!("document:{kind_id}")];
    crate::ask::store::clear(c, user, &id, &asked, &request)
        .await
        .map(Ok)
}

/// An Employee's upload waiting for HR or just decided (#112), as (Proposed change id,
/// filename, type, storage key), for HR (`DecideChange`) or the Employee themselves. A sensitive
/// kind's file is a reveal: it needs `RevealSensitive` and is logged first (TRD §4). None when
/// not found, not allowed, or already approved (it's a Document then) or returned.
pub async fn proposed_file(
    c: &mut PgConnection,
    user: &str,
    item: &str,
) -> sqlx::Result<Option<(String, String, String)>> {
    type Row = (String, Option<String>, String, bool, String, String, String);
    let found: Option<Row> = sqlx::query_as(
        "select r.employee_id::text, e.manager_id::text, i.field,
                (i.new_value::jsonb->>'sensitive')::bool, i.new_value::jsonb->>'filename',
                i.new_value::jsonb->>'mime', i.new_value::jsonb->>'key'
         from change_request_item i join change_request r on r.id = i.request_id
         join employee e on e.id = r.employee_id
         where i.id::text = $1 and i.field like 'document:%' and i.status = 'pending'
           and r.status = 'pending' and e.delete_after is null",
    )
    .bind(item)
    .fetch_optional(&mut *c)
    .await?;
    let Some((employee, manager, field, sensitive, filename, mime, key)) = found else {
        return Ok(None);
    };
    let me = authorize::actor(c, user).await?;
    let target = crate::employee_target(&employee, manager)?;
    let hr = authorize::authorize(&me, Action::DecideChange, &authorize::Target::Company).is_ok();
    let own = me.employee_id.to_string() == employee;
    if !(hr || own) {
        return Ok(None);
    }
    if sensitive {
        if authorize::authorize(&me, Action::RevealSensitive, &target).is_err() {
            return Ok(None);
        }
        log_view(c, user, &employee, &field).await?;
    }
    Ok(Some((filename, mime, key)))
}

/// E1 and E3's "returned" tasks (#112): each upload HR returned in the last 14 days, and that
/// no newer upload of the same kind has followed, as (kind id, kind, HR's note).
pub async fn returned(
    c: &mut PgConnection,
    id: &str,
) -> sqlx::Result<Vec<(String, String, String)>> {
    sqlx::query_as(
        "select i.new_value::jsonb->>'kind_id', i.new_value::jsonb->>'kind', i.decline_note
         from change_request_item i join change_request r on r.id = i.request_id
         where r.employee_id::text = $1 and i.field like 'document:%' and i.status = 'declined'
           and i.decided_at > now() - interval '14 days'
           and not exists (select from change_request_item n join change_request nr on nr.id = n.request_id
                           where nr.employee_id = r.employee_id and n.field like 'document:%'
                             and n.new_value::jsonb->>'kind_id' = i.new_value::jsonb->>'kind_id'
                             and nr.submitted_at > r.submitted_at)
         order by i.decided_at desc",
    )
    .bind(id)
    .fetch_all(c)
    .await
}

/// A Document to download as (filename, type, storage key), for whoever may see it. A
/// sensitive kind's download is a reveal: it needs `RevealSensitive` and is logged first,
/// so a failed log returns nothing (TRD §4). None when not found or not allowed.
pub async fn download(
    c: &mut PgConnection,
    user: &str,
    doc: &str,
) -> sqlx::Result<Option<(String, String, String)>> {
    let found: Option<(String, bool, String, String, String)> = sqlx::query_as(
        "select d.employee_id::text, k.sensitive, d.filename, d.mime_type, d.storage_key
         from document d join document_kind k on k.id = d.kind_id where d.id::text = $1",
    )
    .bind(doc)
    .fetch_optional(&mut *c)
    .await?;
    let Some((employee, sensitive, filename, mime, key)) = found else {
        return Ok(None);
    };
    if !crate::may_read(c, user, &employee, Action::ViewDocuments).await? {
        return Ok(None);
    }
    if sensitive {
        if !crate::may_read(c, user, &employee, Action::RevealSensitive).await? {
            return Ok(None);
        }
        log_view(c, user, &employee, &format!("document:{doc}")).await?;
    }
    Ok(Some((filename, mime, key)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_type_comes_from_the_first_bytes() {
        let mut webp = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
        webp.extend([0; 4]);
        for (bytes, want) in [
            (&b"%PDF-1.7\n"[..], Some("application/pdf")),
            (&[0xFF, 0xD8, 0xFF, 0xE0][..], Some("image/jpeg")),
            (&b"\x89PNG\r\n\x1a\n\0"[..], Some("image/png")),
            (&webp[..], Some("image/webp")),
            (&b"\0\0\0\x18ftypheic\0\0"[..], Some("image/heic")),
            (&b"\0\0\0\x18ftypmp42\0\0"[..], None), // a video, not HEIC
            (&b"hello, I am text named .pdf"[..], None),
            (&b"RIFF"[..], None),
            (&b""[..], None),
        ] {
            assert_eq!(sniff(bytes), want, "{bytes:?}");
        }
    }

    #[test]
    fn names_lose_folders_and_header_breaking_characters() {
        assert_eq!(display_name("C:\\scans\\passport.pdf"), "passport.pdf");
        assert_eq!(display_name("../../etc/passwd"), "passwd");
        assert_eq!(display_name(" \n "), "document");
        assert_eq!(display_name(&"a".repeat(300)).len(), 255);
        assert_eq!(
            header_name("Ruth \"x\"\r\nSet-Cookie: é.pdf"),
            "Ruth _x___Set-Cookie_ _.pdf"
        );
    }
}
