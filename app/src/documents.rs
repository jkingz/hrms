//! S9 Documents (#73, TRD §12): what an upload may be, and the rows behind upload, the list
//! and download. The bytes go through the server's routes and file store, never Postgres.

use crate::authorize::{self, Action};
use crate::employees::{history, log_view};
use crate::{Doc, format};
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
    if !may(c, user, id, Action::ViewDocuments).await? {
        return Ok(None);
    }
    let sensitive = may(c, user, id, Action::RevealSensitive).await?;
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
    if !may(c, user, &employee, Action::ViewDocuments).await? {
        return Ok(None);
    }
    if sensitive {
        if !may(c, user, &employee, Action::RevealSensitive).await? {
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
