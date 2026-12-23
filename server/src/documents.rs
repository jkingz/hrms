//! S9 Documents' upload and download routes (#73, TRD §12). Plain axum routes, as the bytes
//! don't fit a server function; who may do what is decided in `app::documents`.

use crate::files::Files;
use app::{auth, db::in_company, documents};
use axum::{
    extract::{Multipart, Path},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use sqlx::PgPool;

#[derive(Clone)]
pub struct Docs {
    pub pool: PgPool,
    pub files: Files,
}

/// The signed-in (Company, User) from the request's session cookie.
pub(crate) async fn signed_in(pool: &PgPool, headers: &HeaderMap) -> Option<(String, String)> {
    let cookies = headers.get(header::COOKIE).and_then(|v| v.to_str().ok());
    auth::session(pool, cookies).await.ok().flatten()
}

/// `POST /api/documents/{employee}`, a multipart form of `kind`, `expires_on` and `file`.
/// Back to S9 with the upload saved, or the form open with the problem named.
pub async fn upload(
    d: Docs,
    Path(id): Path<String>,
    headers: HeaderMap,
    form: Multipart,
) -> Response {
    let Some((company, user)) = signed_in(&d.pool, &headers).await else {
        return StatusCode::FORBIDDEN.into_response();
    };
    // refuse before reading a byte, so only HR can fill the file store
    let may = in_company(&d.pool, &company, async |c| {
        documents::kinds(c, &user, &id).await
    })
    .await;
    if !matches!(may, Ok(Some(_))) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let to = |q: &str| Redirect::to(&format!("/people/{id}?{q}")).into_response();
    let problem = |p: &str| to(&format!("edit=documents&problem={p}"));
    let (kind, expires, name, bytes) = match read(form).await {
        Ok(read) => read,
        Err(p) => return problem(p),
    };
    if bytes.is_empty() {
        return problem("file");
    }
    let Some(mime) = documents::sniff(&bytes) else {
        return problem("type");
    };
    // shortcut: no antivirus scan; TRD §12 wants one before the first paying client
    let Ok(company_id) = company.parse() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let key = Files::new_key(company_id);
    let size = bytes.len() as i32; // at most documents::MAX, checked while reading
    if let Err(e) = d.files.put(&key, bytes).await {
        tracing::error!(error = %e, "store document");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let saved = in_company(&d.pool, &company, async |c| {
        documents::add(
            c,
            &user,
            &id,
            &kind,
            &expires,
            &name,
            mime,
            size,
            key.as_ref(),
        )
        .await
    })
    .await;
    if !matches!(saved, Ok(Ok(()))) {
        // nothing points at the bytes, so they go too
        if let Err(e) = d.files.delete(&key).await {
            tracing::error!(error = %e, "delete unsaved document");
        }
    }
    match saved {
        // a second copy of the same upload: its bytes are deleted above, the first is saved
        Ok(Ok(())) | Ok(Err("twice")) => to("saved=documents"),
        Ok(Err("denied")) => StatusCode::FORBIDDEN.into_response(),
        Ok(Err(p)) => problem(p),
        Err(e) => {
            tracing::error!(error = %e, "save document");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `POST /api/my-documents` (#112): an Employee's own upload, a multipart form of `kind`,
/// `expires_on` and `file`, sent to HR as a Proposed change. Back to E4 with it sent, or with
/// the problem named.
pub async fn propose(d: Docs, headers: HeaderMap, form: Multipart) -> Response {
    let Some((company, user)) = signed_in(&d.pool, &headers).await else {
        return StatusCode::FORBIDDEN.into_response();
    };
    // refuse before reading a byte, so only an Employee sending their own can fill the store
    let may = in_company(&d.pool, &company, async |c| {
        documents::own_kinds(c, &user).await
    })
    .await;
    if !matches!(may, Ok(Some(_))) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let problem = |p: &str| Redirect::to(&format!("/me/documents?problem={p}")).into_response();
    let (kind, expires, name, bytes) = match read(form).await {
        Ok(read) => read,
        Err(p) => return problem(p),
    };
    if bytes.is_empty() {
        return problem("file");
    }
    let Some(mime) = documents::sniff(&bytes) else {
        return problem("type");
    };
    // shortcut: no antivirus scan; TRD §12 wants one before the first paying client
    let Ok(company_id) = company.parse() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let key = Files::new_key(company_id);
    let size = bytes.len() as i32; // at most documents::MAX, checked while reading
    if let Err(e) = d.files.put(&key, bytes).await {
        tracing::error!(error = %e, "store proposed document");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let saved = in_company(&d.pool, &company, async |c| {
        documents::propose(c, &user, &kind, &expires, &name, mime, size, key.as_ref()).await
    })
    .await;
    if !matches!(saved, Ok(Ok(()))) {
        // nothing points at the bytes, so they go too
        if let Err(e) = d.files.delete(&key).await {
            tracing::error!(error = %e, "delete unsent document");
        }
    }
    match saved {
        Ok(Ok(())) | Ok(Err("twice")) => Redirect::to("/me/documents?sent=1").into_response(),
        Ok(Err("denied")) => StatusCode::FORBIDDEN.into_response(),
        Ok(Err(p)) => problem(p),
        Err(e) => {
            tracing::error!(error = %e, "send document");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `GET /changes/{item}/file` (#112): an upload waiting for HR, shown in the browser (S12's
/// preview), never cached, for HR or the Employee who sent it. A sensitive kind's is logged
/// before any byte is read (TRD §4).
pub async fn proposed_file(d: Docs, Path(item): Path<String>, headers: HeaderMap) -> Response {
    let Some((company, user)) = signed_in(&d.pool, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let found = in_company(&d.pool, &company, async |c| {
        documents::proposed_file(c, &user, &item).await
    })
    .await;
    let (name, mime, key) = match found {
        Ok(Some(found)) => found,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "find proposed document");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    match d.files.get(&key.into()).await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, mime),
                (
                    header::CONTENT_DISPOSITION,
                    format!("inline; filename=\"{}\"", documents::header_name(&name)),
                ),
                (header::CACHE_CONTROL, "no-store".to_owned()),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "read proposed document");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// The form's fields: kind, expiry as typed, the file's display name and its bytes, which
/// stop at `documents::MAX`. Err names the problem.
async fn read(mut form: Multipart) -> Result<(String, String, String, Vec<u8>), &'static str> {
    let (mut kind, mut expires, mut name, mut bytes) = Default::default();
    loop {
        let mut field = match form.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => return Ok((kind, expires, name, bytes)),
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => return Err("size"),
            Err(_) => return Err("file"),
        };
        match field.name() {
            Some("kind") => kind = field.text().await.map_err(|_| "kind")?,
            Some("expires_on") => expires = field.text().await.map_err(|_| "date")?,
            Some("file") => {
                name = documents::display_name(field.file_name().unwrap_or_default());
                bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(|e| {
                    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
                        "size"
                    } else {
                        "file"
                    }
                })? {
                    if bytes.len() + chunk.len() > documents::MAX {
                        return Err("size");
                    }
                    bytes.extend_from_slice(&chunk);
                }
            }
            _ => {}
        }
    }
}

/// Deletes every closed Company whose day has come (TRD §9), with its files. The files go before
/// the commit: nothing finds them once the Company's id is gone, so a storage failure keeps the
/// Company for the next round. Safe to repeat. One Company's failure doesn't stop the others.
pub async fn delete_closed(pool: &PgPool, files: &Files) -> sqlx::Result<()> {
    let companies: Vec<String> = sqlx::query_scalar("select id::text from company_ids() id")
        .fetch_all(pool)
        .await?;
    for company in companies {
        let done: Result<(), Box<dyn std::error::Error + Send + Sync>> =
            in_company(pool, &company, async |c| {
                if app::settings::delete_closed(c).await? {
                    for key in files.all(&company).await? {
                        files.delete(&key).await?;
                    }
                }
                Ok(())
            })
            .await;
        if let Err(e) = done {
            tracing::error!(company_id = company, "delete closed company: {e}");
        }
    }
    Ok(())
}

/// Deletes stored files no Document row points at that are over a day old. A crash between
/// storing the bytes and saving the row leaves one; a newer file may still be being saved.
/// Safe to repeat. Returns how many it deleted.
pub async fn sweep(pool: &PgPool, files: &Files) -> Result<usize, Box<dyn std::error::Error>> {
    let companies: Vec<String> = sqlx::query_scalar("select id::text from company_ids() id")
        .fetch_all(pool)
        .await?;
    let mut deleted = 0;
    for company in companies {
        let old = files
            .older_than(&company, std::time::Duration::from_secs(86_400))
            .await?;
        if old.is_empty() {
            continue;
        }
        // a Document's file, or an upload waiting for HR (#112); a returned one goes
        let kept: Vec<String> = in_company(pool, &company, async |c| {
            sqlx::query_scalar(
                "select storage_key from document
                 union all
                 select i.new_value::jsonb->>'key' from change_request_item i
                 join change_request r on r.id = i.request_id
                 where i.field like 'document:%' and i.status = 'pending' and r.status = 'pending'",
            )
            .fetch_all(c)
            .await
        })
        .await?;
        for key in old.iter().filter(|k| !kept.iter().any(|s| s == k.as_ref())) {
            files.delete(key).await?;
            deleted += 1;
        }
    }
    Ok(deleted)
}

/// `GET /documents/{document}`: the file as an attachment, never cached, for whoever may
/// see it. A sensitive kind's download is logged before any byte is read (TRD §4).
pub async fn download(d: Docs, Path(doc): Path<String>, headers: HeaderMap) -> Response {
    let Some((company, user)) = signed_in(&d.pool, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let found = in_company(&d.pool, &company, async |c| {
        documents::download(c, &user, &doc).await
    })
    .await;
    let (name, mime, key) = match found {
        Ok(Some(found)) => found,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "find document");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    match d.files.get(&key.into()).await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, mime),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{}\"", documents::header_name(&name)),
                ),
                (header::CACHE_CONTROL, "no-store".to_owned()),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "read document");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::app_pool;
    use axum::{
        body::Body,
        extract::{FromRequest, Query},
        http::Request,
    };

    const PDF: &[u8] = b"%PDF-1.7\n%%EOF\n";

    struct World {
        docs: Docs,
        dir: std::path::PathBuf,
        owner: PgPool,
        /// Session cookies: HR, the manager of Ruth, Ruth herself, another Employee
        hr: HeaderMap,
        mia: HeaderMap,
        ruth: HeaderMap,
        ben: HeaderMap,
        ruth_id: String,
        passport: String,
        contract: String,
    }

    fn cookie(c: String) -> HeaderMap {
        HeaderMap::from_iter([(header::COOKIE, c.parse().unwrap())])
    }

    async fn world(owner: PgPool) -> World {
        let hr = app::auth::sign_up(
            &app_pool(&owner, 1).await,
            app::auth::SignUp {
                first_name: "Jordan".into(),
                last_name: "Lee".into(),
                email: "jordan@brightwell.test".into(),
                password: "harbour-lamp-41".into(),
                company_name: "Brightwell Co.".into(),
                time_zone: None,
            },
        )
        .await
        .unwrap();
        // Mia manages Ruth; Ben is no one's manager. Each has an Employee-role login.
        // (CTEs can't see each other's inserts, so the logins are a second statement)
        sqlx::query(
            "with c as (select id from company),
                  m as (insert into employee (company_id, first_name, last_name, work_email, start_date)
                        select id, 'Mia', 'Cole', 'mia@x.test', '2025-01-01' from c returning id, company_id)
             insert into employee (company_id, first_name, last_name, work_email, start_date, manager_id)
             select company_id, 'Ruth', 'Alvarez', 'ruth@x.test', '2026-01-05'::date, id from m
             union all
             select id, 'Ben', 'Okafor', 'ben@x.test', '2025-01-01'::date, null::uuid from c",
        )
        .execute(&owner)
        .await
        .unwrap();
        let (passport, contract): (String, String) = sqlx::query_as(
            "with k as (insert into document_kind (company_id, name, sensitive)
                        select id, n, s from company, (values ('Passport', true), ('Contract', false)) v (n, s)
                        returning id, sensitive)
             select (select id::text from k where sensitive), (select id::text from k where not sensitive)",
        )
        .fetch_one(&owner)
        .await
        .unwrap();
        let ruth_id: String =
            sqlx::query_scalar("select id::text from employee where work_email = 'ruth@x.test'")
                .fetch_one(&owner)
                .await
                .unwrap();
        let mut logins: Vec<String> = sqlx::query_scalar(
            "insert into app_user (company_id, employee_id, email, role)
             select company_id, id, work_email, 'employee' from employee
             where work_email in ('mia@x.test', 'ruth@x.test', 'ben@x.test')
             order by work_email returning id::text",
        )
        .fetch_all(&owner)
        .await
        .unwrap();
        let mut c = owner.acquire().await.unwrap();
        let mut login =
            async |user: &str| cookie(app::auth::start_session(&mut c, user).await.unwrap());
        let ben = login(&logins.remove(0)).await; // by email: ben, mia, ruth
        let mia = login(&logins.remove(0)).await;
        let ruth = login(&logins.remove(0)).await;
        let dir = std::env::temp_dir().join(format!("hrms-docs-{}", uuid::Uuid::new_v4()));
        World {
            docs: Docs {
                pool: app_pool(&owner, 4).await,
                files: Files::local(dir.to_str().unwrap()).unwrap(),
            },
            dir,
            owner,
            hr: cookie(hr),
            mia,
            ruth,
            ben,
            ruth_id,
            passport,
            contract,
        }
    }

    impl World {
        /// Posts a multipart upload for Ruth as whoever holds `who`; returns the status and
        /// where it redirects.
        async fn up(&self, who: &HeaderMap, kind: &str, file: &[u8]) -> (StatusCode, String) {
            let body = format!(
                "--B\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\n{kind}\r\n\
                 --B\r\nContent-Disposition: form-data; name=\"expires_on\"\r\n\r\n\r\n\
                 --B\r\nContent-Disposition: form-data; name=\"file\"; filename=\"scan.pdf\"\r\n\
                 Content-Type: application/pdf\r\n\r\n"
            );
            let mut bytes = body.into_bytes();
            bytes.extend_from_slice(file);
            bytes.extend_from_slice(b"\r\n--B--\r\n");
            let req = Request::builder()
                .header(header::CONTENT_TYPE, "multipart/form-data; boundary=B")
                .body(Body::from(bytes))
                .unwrap();
            let form = Multipart::from_request(req, &()).await.unwrap();
            let res = upload(
                self.docs.clone(),
                Path(self.ruth_id.clone()),
                who.clone(),
                form,
            )
            .await;
            let to = res
                .headers()
                .get(header::LOCATION)
                .map_or(String::new(), |l| l.to_str().unwrap().to_owned());
            (res.status(), to)
        }

        async fn get(&self, who: &HeaderMap, doc: &str) -> Response {
            download(self.docs.clone(), Path(doc.to_owned()), who.clone()).await
        }

        async fn doc_id(&self, kind: &str) -> String {
            sqlx::query_scalar("select id::text from document where kind_id::text = $1")
                .bind(kind)
                .fetch_one(&self.owner)
                .await
                .unwrap()
        }

        fn stored(&self) -> usize {
            walk(&self.dir)
        }
    }

    fn walk(dir: &std::path::Path) -> usize {
        std::fs::read_dir(dir).map_or(0, |d| {
            d.flatten()
                .map(|e| {
                    if e.path().is_dir() {
                        walk(&e.path())
                    } else {
                        1
                    }
                })
                .sum()
        })
    }

    async fn views(owner: &PgPool) -> i64 {
        sqlx::query_scalar("select count(*) from sensitive_view")
            .fetch_one(owner)
            .await
            .unwrap()
    }

    // S20's export route lives in access_log.rs; tested here to share this module's World
    #[sqlx::test(migrations = "../migrations")]
    async fn only_hr_exports_the_access_log_and_each_export_is_logged(owner: PgPool) {
        let w = world(owner).await;
        let export = async |who: &HeaderMap| {
            crate::access_log::export(w.docs.pool.clone(), Query(Default::default()), who.clone())
                .await
        };
        for who in [&w.mia, &w.ruth, &w.ben, &HeaderMap::new()] {
            assert_eq!(export(who).await.status(), StatusCode::NOT_FOUND);
        }
        assert_eq!(views(&w.owner).await, 0, "a refused export logs nothing");

        let res = export(&w.hr).await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()[header::CONTENT_DISPOSITION],
            "attachment; filename=\"access-log.csv\""
        );
        assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
        let logged: (Option<String>, String, String) =
            sqlx::query_as("select employee_id::text, field, viewed_by_name from sensitive_view")
                .fetch_one(&w.owner)
                .await
                .unwrap();
        assert_eq!(
            logged,
            (None, "access_log_export".into(), "Jordan Lee".into())
        );
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn only_hr_uploads_and_a_failed_save_leaves_no_stored_file(owner: PgPool) {
        let w = world(owner).await;
        // a manager, the Employee themselves and another Employee are refused before a byte is stored
        for who in [&w.mia, &w.ruth, &w.ben] {
            // text, not a PDF: refused as 403, not as a wrong type, so nothing was even read
            assert_eq!(
                w.up(who, &w.contract, b"just text").await.0,
                StatusCode::FORBIDDEN
            );
            assert_eq!(w.up(who, &w.contract, PDF).await.0, StatusCode::FORBIDDEN);
        }
        assert_eq!(
            w.up(&HeaderMap::new(), &w.contract, PDF).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(w.stored(), 0);
        // an unknown kind fails the save; the stored bytes are deleted again
        let missing = "00000000-0000-0000-0000-000000000000";
        let (status, to) = w.up(&w.hr, missing, PDF).await;
        assert_eq!(
            (status, to.ends_with("problem=kind")),
            (StatusCode::SEE_OTHER, true)
        );
        assert_eq!(w.stored(), 0);
        // while a good upload keeps its file
        let (status, to) = w.up(&w.hr, &w.contract, PDF).await;
        assert_eq!(
            (status, to.ends_with("saved=documents")),
            (StatusCode::SEE_OTHER, true)
        );
        assert_eq!(w.stored(), 1);
        // the same file sent twice (a double click) is saved once, and the second copy's bytes go
        let (status, to) = w.up(&w.hr, &w.contract, PDF).await;
        assert_eq!(
            (status, to.ends_with("saved=documents")),
            (StatusCode::SEE_OTHER, true)
        );
        assert_eq!(w.stored(), 1);
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn downloads_go_to_hr_and_the_employee_only_and_a_sensitive_one_is_logged_first(
        owner: PgPool,
    ) {
        let w = world(owner).await;
        w.up(&w.hr, &w.passport, PDF).await;
        w.up(&w.hr, &w.contract, PDF).await;
        let (secret, plain) = (w.doc_id(&w.passport).await, w.doc_id(&w.contract).await);

        // their manager and another Employee get 404, for both kinds, and nothing is logged
        for who in [&w.mia, &w.ben, &HeaderMap::new()] {
            for doc in [&secret, &plain] {
                assert_eq!(w.get(who, doc).await.status(), StatusCode::NOT_FOUND);
            }
        }
        assert_eq!(views(&w.owner).await, 0);

        // HR and Ruth herself get the file as an attachment; each sensitive one is one logged view
        for who in [&w.hr, &w.ruth] {
            let res = w.get(who, &plain).await;
            assert_eq!(res.status(), StatusCode::OK);
            assert_eq!(
                res.headers()[header::CONTENT_DISPOSITION],
                "attachment; filename=\"scan.pdf\""
            );
            assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
            assert_eq!(w.get(who, &secret).await.status(), StatusCode::OK);
        }
        assert_eq!(views(&w.owner).await, 2);

        // the file is gone from the store: an error, and the view stays logged (TRD §4 logs first)
        std::fs::remove_dir_all(&w.dir).unwrap();
        assert_eq!(
            w.get(&w.hr, &secret).await.status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(views(&w.owner).await, 3);
    }

    /// The tables with a row that mentions `text` anywhere.
    async fn mentions(owner: &PgPool, text: &str) -> Vec<String> {
        sqlx::query_scalar(
            "select tablename::text from pg_tables where schemaname = 'public' and (xpath('/row/n/text()',
                    query_to_xml(format('select count(*) n from %I t where t::text like %L', tablename, '%' || $1 || '%'),
                                 false, true, '')))[1]::text::int > 0 order by 1",
        )
        .bind(text)
        .fetch_all(owner)
        .await
        .unwrap()
    }

    /// Ruth has a row everywhere an Employee can; she also wrote Ben's history, managed Al (who
    /// left before her and is kept longer), came from an import, and her Manager was told of her leave.
    async fn everywhere(owner: &PgPool) {
        sqlx::raw_sql(
            "create temp table ruth as select e.id, e.company_id, u.id as user_id from employee e join app_user u on u.employee_id = e.id where e.first_name = 'Ruth';
             create temp table ben as select id from employee where first_name = 'Ben';
             insert into pay_rate (company_id, employee_id, amount, frequency, effective_date) select company_id, id, 3000, 'monthly', '2026-01-05' from ruth;
             insert into employee_sensitive (company_id, employee_id, bank_name) select company_id, id, 'Alvarez Bank' from ruth;
             insert into emergency_contact (company_id, employee_id, name, phone) select company_id, id, 'Leo Alvarez', '555' from ruth;
             insert into leave_type (company_id, name, yearly_allowance) select id, 'Annual', 20 from company;
             insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance) select r.company_id, r.id, t.id, 2026, 20 from ruth r, leave_type t;
             insert into leave_request (company_id, employee_id, leave_type_id, start_date, end_date, days, status, approver_id)
                select r.company_id, r.id, t.id, '2026-02-02', '2026-02-02', 1, 'approved', m.id from ruth r, leave_type t, employee m where m.first_name = 'Mia';
             insert into leave_request_month (company_id, request_id, month, days) select company_id, id, '2026-02-01', 1 from leave_request;
             insert into notification (company_id, user_id, kind, subject_type, subject_id, body)
                select l.company_id, u.id, 'leave_called_off', 'leave_request', l.id, 'Ruth Alvarez''s leave was called off' from leave_request l join app_user u on u.employee_id = l.approver_id;
             insert into change_request (company_id, employee_id, submitted_by) select company_id, id, user_id from ruth;
             insert into change_request_item (company_id, request_id, field, new_value) select company_id, id, 'last_name', 'Alvarez-Cole' from change_request;
             insert into ask (company_id, employee_id, field, asked_by_name) select company_id, id, 'phone', 'Jordan Lee' from ruth;
             insert into invite (token_hash, company_id, employee_id, expires_at) select '\\x01', company_id, id, now() from ruth;
             insert into sensitive_view (company_id, employee_id, field, viewed_by_name) select company_id, id, 'pay', 'Jordan Lee' from ruth;
             insert into import_job (company_id, filename, status) select company_id, 'people.csv', 'imported' from ruth;
             insert into import_row (company_id, job_id, row_number, data, employee_id) select r.company_id, j.id, 1, '[\"Ruth\", \"Alvarez\"]', r.id from ruth r, import_job j;
             insert into field_change (company_id, employee_id, entity, field, new_value, source, changed_by, changed_by_name)
                select r.company_id, b.id, 'employee', 'job_title', 'Lead', 'manual', r.user_id, 'Ruth Alvarez' from ruth r, ben b;
             insert into employee (company_id, first_name, last_name, work_email, start_date, end_date, delete_after, manager_id)
                select company_id, 'Al', 'Reed', 'al@x.test', '2020-01-01', '2021-01-01', '2099-01-01', id from ruth;
             insert into payroll_export (company_id, period_start, period_end, exported_by, columns, rows, employee_ids)
                select company_id, '2026-01-01', '2026-01-31', user_id, '[\"Name\"]', '[[\"Ruth Alvarez\"]]', array[id] from ruth;
             drop table ruth, ben",
        )
        .execute(owner)
        .await
        .unwrap();
    }

    // the Purge job lives in jobs.rs; tested here to share this module's World and its files
    #[sqlx::test(migrations = "../migrations")]
    async fn a_purge_leaves_nothing_of_the_employee_but_their_name_as_author_and_past_exports(
        owner: PgPool,
    ) {
        let w = world(owner).await;
        w.up(&w.hr, &w.passport, PDF).await;
        everywhere(&w.owner).await;
        // moves the clock: every date that matters slides back instead
        let wait = async |days: i32| {
            sqlx::query("update employee set start_date = start_date - $1, end_date = end_date - $1, delete_after = delete_after - $1 where first_name = 'Ruth'")
                .bind(days)
                .execute(&w.owner)
                .await
                .unwrap();
            for company in std::fs::read_dir(&w.dir).unwrap().flatten() {
                for file in std::fs::read_dir(company.path()).unwrap().flatten() {
                    let file = std::fs::File::options()
                        .write(true)
                        .open(file.path())
                        .unwrap();
                    let then = file.metadata().unwrap().modified().unwrap()
                        - std::time::Duration::from_secs(86_400 * u64::try_from(days).unwrap());
                    file.set_modified(then).unwrap();
                }
            }
        };
        let round = async || {
            assert!(
                crate::jobs::run_round(&w.docs.pool, crate::jobs::JOBS)
                    .await
                    .unwrap()
            );
            sweep(&w.docs.pool, &w.docs.files).await.unwrap()
        };
        sqlx::query("update employee set start_date = '2020-01-06', end_date = current_date + 1, offboard_reason = 'Resigned' where first_name = 'Ruth'")
            .execute(&w.owner)
            .await
            .unwrap();

        // her last day passes: archived, and kept to the day before the Purge date
        wait(3).await;
        assert_eq!(round().await, 0);
        let left: i32 = sqlx::query_scalar(
            "select delete_after - current_date from employee where first_name = 'Ruth'",
        )
        .fetch_one(&w.owner)
        .await
        .unwrap();
        assert!(left > 2000, "72 months: {left} days");
        wait(left - 2).await;
        assert_eq!(round().await, 0);
        assert!(
            mentions(&w.owner, &w.ruth_id)
                .await
                .contains(&"document".to_owned())
        );
        assert_eq!(w.stored(), 1);

        // the Purge date: everything goes, and the file after it; a second round finds nothing
        wait(3).await;
        assert_eq!(round().await, 1);
        assert_eq!(w.stored(), 0);
        assert_eq!(round().await, 0);
        assert_eq!(mentions(&w.owner, &w.ruth_id).await, ["payroll_export"]);
        assert_eq!(
            mentions(&w.owner, "Alvarez").await,
            ["field_change", "payroll_export"]
        );
        let kept: (String, String) = sqlx::query_as(
            "select (select string_agg(first_name, ',' order by first_name) from employee),
                    (select changed_by_name || ' ' || (changed_by is null) from field_change where new_value = 'Lead')",
        )
        .fetch_one(&w.owner)
        .await
        .unwrap();
        assert_eq!(
            kept,
            ("Al,Ben,Jordan,Mia".into(), "Ruth Alvarez true".into())
        );
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn a_closed_company_locks_everyone_out_and_is_deleted_with_its_files_30_days_later(
        owner: PgPool,
    ) {
        use app::auth::{SignUp, session, sign_in, sign_up};
        let w = world(owner).await;
        w.up(&w.hr, &w.passport, PDF).await;
        everywhere(&w.owner).await;
        let one = async |sql: &'static str| -> String {
            sqlx::query_scalar(sql).fetch_one(&w.owner).await.unwrap()
        };
        let company = one("select id::text from company").await;
        let hr = one("select id::text from app_user where email = 'jordan@brightwell.test'").await;
        let ruth = one("select id::text from app_user where email = 'ruth@x.test'").await;
        // a second Company, with a file, that must be left alone
        let pool = &w.docs.pool;
        let other = sign_up(
            pool,
            SignUp {
                first_name: "Olga".into(),
                last_name: "Other".into(),
                email: "olga@other.test".into(),
                password: "harbour-lamp-41".into(),
                company_name: "Other Co.".into(),
                time_zone: None,
            },
        )
        .await
        .unwrap();
        let other_id = one("select id::text from company where name = 'Other Co.'").await;
        let theirs = Files::new_key(other_id.parse().unwrap());
        w.docs.files.put(&theirs, PDF.to_vec()).await.unwrap();

        let close = async |user: &str, name: &str| {
            in_company(pool, &company, async |c| {
                app::settings::close(c, user, name).await
            })
            .await
            .unwrap()
        };
        let live = async |h: &HeaderMap| {
            session(pool, h[header::COOKIE].to_str().ok())
                .await
                .unwrap()
                .is_some()
        };
        // only an HR admin, and only with the name typed
        assert!(close(&ruth, "Brightwell Co.").await.is_err());
        assert!(close(&hr, "Brightwell").await.is_err());
        assert!(live(&w.hr).await && live(&w.ruth).await);

        assert_eq!(close(&hr, " Brightwell Co. ").await, Ok(()));
        for who in [&w.hr, &w.mia, &w.ruth, &w.ben] {
            assert!(!live(who).await);
        }
        let ip = std::net::IpAddr::from([127, 0, 0, 1]);
        let back = sign_in(pool, "jordan@brightwell.test", "harbour-lamp-41".into(), ip).await;
        assert_eq!(back.unwrap(), None);
        assert!(live(&cookie(other)).await);
        assert_eq!(
            one("select (delete_on - (now() at time zone time_zone)::date)::text from company where name = 'Brightwell Co.'").await,
            "30"
        );

        // moves the clock: the date slides back instead
        let wait = async |days: i32| {
            sqlx::query("update company set delete_on = delete_on - $1")
                .bind(days)
                .execute(&w.owner)
                .await
                .unwrap();
            assert!(
                crate::jobs::run_round(pool, crate::jobs::JOBS)
                    .await
                    .unwrap()
            );
            delete_closed(pool, &w.docs.files).await.unwrap();
        };
        wait(29).await;
        assert!(!mentions(&w.owner, &company).await.is_empty());
        assert!(w.docs.files.get(&theirs).await.is_ok());
        assert_eq!(w.docs.files.all(&company).await.unwrap().len(), 1);

        // two days on, so the day itself was missed: nothing of it is left, in any table or in storage
        wait(3).await;
        for trace in [&company, "Brightwell", "Alvarez", "Jordan"] {
            assert_eq!(
                mentions(&w.owner, trace).await,
                Vec::<String>::new(),
                "{trace}"
            );
        }
        assert_eq!(one("select count(*)::text from session").await, "1");
        assert!(w.docs.files.all(&company).await.unwrap().is_empty());
        assert_eq!(
            one("select string_agg(name, ',') from company").await,
            "Other Co."
        );
        assert!(w.docs.files.get(&theirs).await.is_ok());
        std::fs::remove_dir_all(&w.dir).unwrap();
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn the_sweep_deletes_only_old_files_no_document_points_at(owner: PgPool) {
        let w = world(owner).await;
        w.up(&w.hr, &w.contract, PDF).await; // a saved document, whose file is old too
        let company: String = sqlx::query_scalar("select id::text from company")
            .fetch_one(&w.owner)
            .await
            .unwrap();
        let (old, fresh) = (
            Files::new_key(company.parse().unwrap()),
            Files::new_key(company.parse().unwrap()),
        );
        for key in [&old, &fresh] {
            w.docs.files.put(key, PDF.to_vec()).await.unwrap();
        }
        let age = |path: std::path::PathBuf| {
            let two_days =
                std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(two_days)
                .unwrap();
        };
        age(w.dir.join(old.as_ref()));
        let saved: String = sqlx::query_scalar("select storage_key from document")
            .fetch_one(&w.owner)
            .await
            .unwrap();
        age(w.dir.join(saved));

        assert_eq!(sweep(&w.docs.pool, &w.docs.files).await.unwrap(), 1);
        assert_eq!(w.stored(), 2, "the saved file and the fresh one stay");
        assert!(w.docs.files.get(&fresh).await.is_ok());
        assert_eq!(
            sweep(&w.docs.pool, &w.docs.files).await.unwrap(),
            0,
            "safe to repeat"
        );
        std::fs::remove_dir_all(&w.dir).unwrap();
    }
}
