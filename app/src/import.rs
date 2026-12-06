//! S5 CSV import (#95, TRD §8): reading a file, matching its columns, checking each row on its
//! own, and writing the valid ones as Employees in one transaction. Server only.
//! The upload and the two form posts are routes in `server/src/import.rs`; the page is
//! `import_page.rs`. Until Import is pressed only `import_job` and `import_row` are written.

use crate::auth::valid_email;
use crate::authorize::{Action, Target, actor, authorize};
use crate::employees::{self, Change, LIMIT, NewEmployee};
use crate::format::{date, parse_amount, parse_date};
use crate::import_page::{JobView, Problem};
use crate::inbox::RowToFix;
use crate::{EMPLOYMENT, FREQUENCY};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_ROWS: usize = 1000;
/// Rows of a file shown as problems at once.
const SHOWN: usize = 200;

/// (key, label, other names a column may have). The label is also matched and is the template's header.
pub const FIELDS: [(&str, &str, &[&str]); 11] = [
    (
        "first_name",
        "First name",
        &["firstname", "given name", "forename"],
    ),
    (
        "last_name",
        "Last name",
        &["lastname", "surname", "family name"],
    ),
    (
        "work_email",
        "Work email",
        &["email", "e mail", "email address"],
    ),
    (
        "start_date",
        "Start date",
        &["start", "hire date", "date started"],
    ),
    ("job_title", "Job title", &["title", "position", "role"]),
    ("department", "Department", &["dept", "team"]),
    (
        "employment_type",
        "Employment type",
        &["type", "contract type"],
    ),
    (
        "manager",
        "Manager email",
        &["manager", "reports to", "line manager"],
    ),
    (
        "pay",
        "Pay amount",
        &["pay", "salary", "amount", "compensation"],
    ),
    (
        "pay_from",
        "Pay effective date",
        &["pay from", "effective date", "pay start"],
    ),
    (
        "pay_frequency",
        "Pay frequency",
        &["frequency", "pay period"],
    ),
];
// Employment type too: S11 asks for it, so an Employee never lacks one
const REQUIRED: [&str; 5] = [
    "first_name",
    "last_name",
    "work_email",
    "start_date",
    "employment_type",
];

/// The template: every field as a column, with one example row. UTF-8 with a BOM, as Excel wants.
pub fn template() -> String {
    let head: Vec<&str> = FIELDS.iter().map(|f| f.1).collect();
    format!(
        "\u{feff}{}\r\nRuth,Alvarez,ruth@example.com,2026-01-05,Designer,Design,Full-time,boss@example.com,4500.00,2026-01-05,Monthly\r\n",
        head.join(",")
    )
}

fn norm(s: &str) -> String {
    s.replace(['_', '-'], " ").trim().to_lowercase()
}

/// The field a column named `header` fills, by name or alias.
fn guess(header: &str) -> Option<&'static str> {
    let h = norm(header);
    FIELDS
        .iter()
        .find(|(k, l, a)| norm(k) == h || norm(l) == h || a.contains(&h.as_str()))
        .map(|f| f.0)
}

/// A file as (column names, rows padded to as many cells), or the problem: `size`, `type` (not
/// UTF-8 text), `csv` (a quote never closes), `empty` or `rows`.
pub fn parse(bytes: &[u8]) -> Result<(Vec<String>, Vec<Vec<String>>), &'static str> {
    if bytes.len() > MAX_BYTES {
        return Err("size");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "type")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains('\0') {
        return Err("type");
    }
    // the separator is whichever of , and ; the first line has more of, outside quotes
    let (mut quoted, mut commas, mut semis) = (false, 0, 0);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\r' | '\n' if !quoted => break,
            ',' if !quoted => commas += 1,
            ';' if !quoted => semis += 1,
            _ => {}
        }
    }
    let sep = if semis > commas { ';' } else { ',' };
    // RFC 4180: "" inside quotes is one quote, and a quoted cell may hold separators and line breaks
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            _ if quoted => cell.push(c),
            '"' if cell.is_empty() => quoted = true,
            c if c == sep => row.push(std::mem::take(&mut cell)),
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if quoted {
        return Err("csv");
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    // shortcut: blank lines are dropped, so a row number can differ from the spreadsheet's when the file has some
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    if rows.is_empty() {
        return Err("empty");
    }
    let headers: Vec<String> = rows.remove(0).iter().map(|h| h.trim().to_owned()).collect();
    if rows.is_empty() {
        return Err("empty");
    }
    if rows.len() > MAX_ROWS {
        return Err("rows");
    }
    for r in &mut rows {
        r.resize(headers.len(), String::new());
    }
    Ok((headers, rows))
}

/// One row's trimmed values by field key, for the matched columns only.
pub type Row = BTreeMap<&'static str, String>;

pub struct Ctx {
    pub date_format: String,
    pub number_format: String,
    pub currency: String,
    /// (id, name) of the active Departments
    pub departments: Vec<(String, String)>,
    /// current Employees by lowercase work email
    pub emails: HashMap<String, String>,
}

/// A typed date in the Company's format, or ISO.
fn day(v: &str, ctx: &Ctx) -> Option<String> {
    parse_date(v, &ctx.date_format).or_else(|| parse_date(v, "YYYY-MM-DD"))
}

fn pick(v: &str, options: &[(&'static str, &str)]) -> Option<&'static str> {
    let n = norm(v);
    options
        .iter()
        .find(|(k, l)| norm(k) == n || norm(l) == n)
        .map(|o| o.0)
}

/// Each row's problems as (field key, message), none for a valid row. Rows are checked on their
/// own; a duplicate email blames the later row, and rows past the Company's 200 Employees fail in
/// file order. A manager must be a current Employee or another valid row.
pub fn check(rows: &[Row], ctx: &Ctx) -> Vec<Vec<(&'static str, String)>> {
    let mut out: Vec<Vec<(&'static str, String)>> = vec![vec![]; rows.len()];
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        let get = |k: &str| r.get(k).map_or("", String::as_str);
        let e = &mut out[i];
        for (k, label) in [("first_name", "First name"), ("last_name", "Last name")] {
            match get(k).chars().count() {
                0 => e.push((k, format!("{label} is missing"))),
                1..=200 => {}
                _ => e.push((k, format!("{label} is over 200 characters"))),
            }
        }
        let email = get("work_email").to_lowercase();
        if email.is_empty() {
            e.push((
                "work_email",
                "Work email is missing. Each person needs one to sign in".into(),
            ));
        } else if !valid_email(&email) {
            e.push(("work_email", "Not an email address".into()));
        } else if ctx.emails.contains_key(&email) {
            e.push((
                "work_email",
                "An employee already has this work email".into(),
            ));
        } else if let Some(j) = seen.get(&email) {
            e.push(("work_email", format!("Same work email as row {}", j + 2)));
        } else {
            seen.insert(email, i);
        }
        let start = day(get("start_date"), ctx);
        if get("start_date").is_empty() {
            e.push(("start_date", "Start date is missing".into()));
        } else if start.is_none() {
            e.push(("start_date", format!("Not a date. Use {}", ctx.date_format)));
        }
        if get("job_title").chars().count() > 200 {
            e.push(("job_title", "Job title is over 200 characters".into()));
        }
        let dept = get("department");
        if !dept.is_empty()
            && !ctx
                .departments
                .iter()
                .any(|d| d.1.to_lowercase() == dept.to_lowercase())
        {
            e.push((
                "department",
                "No department has this name. Add it in Settings first".into(),
            ));
        }
        if get("employment_type").is_empty() {
            e.push(("employment_type", "Employment type is missing".into()));
        } else if pick(get("employment_type"), &EMPLOYMENT).is_none() {
            e.push((
                "employment_type",
                "Use Full-time, Part-time or Contractor".into(),
            ));
        }
        // pay columns mean nothing without an amount
        if !get("pay").is_empty() {
            if parse_amount(get("pay"), &ctx.currency, &ctx.number_format).is_none() {
                e.push(("pay", "Not an amount".into()));
            }
            if !get("pay_frequency").is_empty() && pick(get("pay_frequency"), &FREQUENCY).is_none()
            {
                e.push((
                    "pay_frequency",
                    "Use Hourly, Weekly, Fortnightly, Monthly or Yearly".into(),
                ));
            }
            if !get("pay_from").is_empty() {
                match day(get("pay_from"), ctx) {
                    None => e.push(("pay_from", format!("Not a date. Use {}", ctx.date_format))),
                    Some(d) if start.as_ref().is_some_and(|s| d < *s) => {
                        e.push(("pay_from", "Pay can't start before the start date".into()));
                    }
                    Some(_) => {}
                }
            }
        }
    }
    let mut room = (LIMIT as usize).saturating_sub(ctx.emails.len());
    for e in out.iter_mut().filter(|e| e.is_empty()) {
        if room == 0 {
            e.push((
                "work_email",
                format!("Your company is at its limit of {LIMIT} people"),
            ));
        } else {
            room -= 1;
        }
    }
    // a manager that is itself dropped for a manager problem drops its reports too, so repeat until none changes
    loop {
        let in_file: HashSet<String> = (0..rows.len())
            .filter(|i| out[*i].is_empty())
            .map(|i| {
                rows[i]
                    .get("work_email")
                    .map_or_else(String::new, |m| m.to_lowercase())
            })
            .collect();
        let mut changed = false;
        for (i, r) in rows.iter().enumerate() {
            if !out[i].is_empty() {
                continue;
            }
            let m = r
                .get("manager")
                .map_or_else(String::new, |m| m.to_lowercase());
            let own = r
                .get("work_email")
                .map_or_else(String::new, |m| m.to_lowercase());
            if m == own && !m.is_empty() {
                out[i].push(("manager", "Someone can't manage themselves".into()));
            } else if !m.is_empty() && !ctx.emails.contains_key(&m) && !in_file.contains(&m) {
                out[i].push((
                    "manager",
                    "No current employee or valid row has this work email".into(),
                ));
            } else {
                continue;
            }
            changed = true;
        }
        if !changed {
            break;
        }
    }
    out
}

async fn allowed(c: &mut PgConnection, user: &str) -> sqlx::Result<bool> {
    let me = actor(c, user).await?;
    Ok(authorize(&me, Action::Import, &Target::Company).is_ok())
}

async fn ctx(c: &mut PgConnection) -> sqlx::Result<Ctx> {
    let (date_format, number_format, currency) =
        sqlx::query_as("select date_format, number_format, currency::text from company")
            .fetch_one(&mut *c)
            .await?;
    let departments =
        sqlx::query_as("select id::text, name from department where archived_at is null")
            .fetch_all(&mut *c)
            .await?;
    let emails: Vec<(String, String)> = sqlx::query_as(
        "select lower(work_email::text), id::text from employee where delete_after is null",
    )
    .fetch_all(c)
    .await?;
    Ok(Ctx {
        date_format,
        number_format,
        currency,
        departments,
        emails: emails.into_iter().collect(),
    })
}

/// A stored job: its file name, whether it was imported, the (column, field) matches and each
/// row as (number, cells, stored problems, became an Employee).
type JobRow = (i32, Vec<String>, Vec<(String, String)>, bool);
struct Job {
    filename: String,
    imported: bool,
    columns: Vec<(String, Option<&'static str>)>,
    rows: Vec<JobRow>,
}

async fn load(c: &mut PgConnection, job: &str) -> sqlx::Result<Option<Job>> {
    let head: Option<(String, bool)> =
        sqlx::query_as("select filename, status = 'imported' from import_job where id::text = $1")
            .bind(job)
            .fetch_optional(&mut *c)
            .await?;
    let Some((filename, imported)) = head else {
        return Ok(None);
    };
    let columns: Vec<(String, Option<String>)> = sqlx::query_as(
        "select h->>'header', h->>'field'
         from import_job j, jsonb_array_elements(j.header_matching) with ordinality t (h, o)
         where j.id::text = $1 order by o",
    )
    .bind(job)
    .fetch_all(&mut *c)
    .await?;
    type R = (i32, Vec<String>, Vec<String>, Vec<String>, bool);
    let rows: Vec<R> = sqlx::query_as(
        "select row_number, array(select jsonb_array_elements_text(data)),
                array(select e->>'field' from jsonb_array_elements(errors) e),
                array(select e->>'message' from jsonb_array_elements(errors) e),
                employee_id is not null
         from import_row where job_id::text = $1 order by row_number",
    )
    .bind(job)
    .fetch_all(c)
    .await?;
    Ok(Some(Job {
        filename,
        imported,
        columns: columns
            .into_iter()
            .map(|(h, f)| {
                (
                    h,
                    f.and_then(|f| FIELDS.iter().find(|x| x.0 == f).map(|x| x.0)),
                )
            })
            .collect(),
        rows: rows
            .into_iter()
            .map(|(n, cells, fs, ms, done)| (n, cells, fs.into_iter().zip(ms).collect(), done))
            .collect(),
    }))
}

impl Job {
    fn by_field(&self) -> Vec<Row> {
        self.rows
            .iter()
            .map(|(_, cells, ..)| {
                self.columns
                    .iter()
                    .zip(cells)
                    .filter_map(|((_, f), v)| Some(((*f)?, v.trim().to_owned())))
                    .collect()
            })
            .collect()
    }
}

/// Stores an uploaded file as a new job, its columns matched by name. Nothing else is written.
/// `Err` is the problem (see `parse`), or `denied`.
pub async fn create(
    c: &mut PgConnection,
    user: &str,
    filename: &str,
    bytes: &[u8],
) -> sqlx::Result<Result<String, &'static str>> {
    if !allowed(c, user).await? {
        return Ok(Err("denied"));
    }
    let (headers, rows) = match parse(bytes) {
        Ok(p) => p,
        Err(p) => return Ok(Err(p)),
    };
    let mut used = Vec::new();
    let fields: Vec<&str> = headers
        .iter()
        .map(|h| match guess(h) {
            Some(f) if !used.contains(&f) => {
                used.push(f);
                f
            }
            _ => "",
        })
        .collect();
    let job: String = sqlx::query_scalar(
        "insert into import_job (company_id, filename, header_matching, created_by)
         select u.company_id, $2,
                (select jsonb_agg(jsonb_build_object('header', h, 'field', nullif(f, '')) order by o)
                 from unnest($3::text[], $4::text[]) with ordinality t (h, f, o)), u.id
         from app_user u where u.id = $1::uuid
         returning id::text",
    )
    .bind(user)
    .bind(filename)
    .bind(&headers)
    .bind(&fields)
    .fetch_one(&mut *c)
    .await?;
    // one flat array of cells, cut into rows by the column count (no nested arrays in sqlx)
    let cells: Vec<&str> = rows.iter().flatten().map(String::as_str).collect();
    sqlx::query(
        "insert into import_row (company_id, job_id, row_number, data)
         select j.company_id, j.id, ((o - 1) / $2 + 2)::int, to_jsonb(array_agg(v order by o))
         from import_job j, unnest($3::text[]) with ordinality t (v, o)
         where j.id::text = $1 group by j.company_id, j.id, (o - 1) / $2",
    )
    .bind(&job)
    .bind(headers.len() as i64)
    .bind(&cells)
    .execute(c)
    .await?;
    Ok(Ok(job))
}

/// Saves HR's column choices (`choices[i]` is the field key for column i, "" to skip it) and
/// marks the job previewed. `Err`: `denied`, `gone` (no such job, or already imported), `twice`
/// (a field matched to two columns) or `required` (a required field has no column).
pub async fn save_matching(
    c: &mut PgConnection,
    user: &str,
    job: &str,
    choices: &[String],
) -> sqlx::Result<Result<(), &'static str>> {
    if !allowed(c, user).await? {
        return Ok(Err("denied"));
    }
    let Some(found) = load(c, job).await?.filter(|j| !j.imported) else {
        return Ok(Err("gone"));
    };
    let fields: Vec<&str> = (0..found.columns.len())
        .map(|i| {
            let f = choices.get(i).map_or("", String::as_str);
            FIELDS.iter().find(|x| x.0 == f).map_or("", |x| x.0)
        })
        .collect();
    let named: Vec<&&str> = fields.iter().filter(|f| !f.is_empty()).collect();
    if named
        .iter()
        .enumerate()
        .any(|(i, f)| named[..i].contains(f))
    {
        return Ok(Err("twice"));
    }
    if REQUIRED.iter().any(|r| !fields.contains(r)) {
        return Ok(Err("required"));
    }
    let headers: Vec<&str> = found.columns.iter().map(|c| c.0.as_str()).collect();
    sqlx::query(
        "update import_job set status = 'previewed', header_matching =
            (select jsonb_agg(jsonb_build_object('header', h, 'field', nullif(f, '')) order by o)
             from unnest($2::text[], $3::text[]) with ordinality t (h, f, o))
         where id::text = $1",
    )
    .bind(job)
    .bind(&headers)
    .bind(&fields)
    .execute(c)
    .await?;
    Ok(Ok(()))
}

/// The template, for whoever may import.
pub async fn may_import(c: &mut PgConnection, user: &str) -> sqlx::Result<bool> {
    allowed(c, user).await
}

/// What S5 shows of a job: the columns and their matches, the counts, and the rows to fix. None
/// when not found or not allowed. An imported job shows the problems it stored.
pub async fn view(c: &mut PgConnection, user: &str, job: &str) -> sqlx::Result<Option<JobView>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    let Some(found) = load(c, job).await? else {
        return Ok(None);
    };
    let errors = if found.imported {
        found
            .rows
            .iter()
            .map(|r| {
                r.2.iter()
                    .map(|(f, m)| {
                        (
                            FIELDS
                                .iter()
                                .find(|x| x.0 == f.as_str())
                                .map_or("", |x| x.0),
                            m.clone(),
                        )
                    })
                    .collect()
            })
            .collect()
    } else {
        check(&found.by_field(), &ctx(c).await?)
    };
    let label = |k: &str| {
        FIELDS
            .iter()
            .find(|f| f.0 == k)
            .map_or("", |f| f.1)
            .to_owned()
    };
    let by_field = found.by_field();
    let bad: Vec<usize> = (0..errors.len())
        .filter(|i| !errors[*i].is_empty())
        .collect();
    let problems = bad
        .iter()
        .take(SHOWN)
        .map(|&i| {
            let r = &by_field[i];
            let who = [r.get("first_name"), r.get("last_name")]
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" ");
            Problem {
                row: found.rows[i].0,
                who,
                messages: errors[i]
                    .iter()
                    .map(|(f, m)| (label(f), m.clone()))
                    .collect(),
            }
        })
        .collect();
    let example = |i: usize| {
        found
            .rows
            .iter()
            .map(|r| r.1[i].trim())
            .find(|v| !v.is_empty())
            .unwrap_or("")
            .to_owned()
    };
    Ok(Some(JobView {
        id: job.to_owned(),
        filename: found.filename.clone(),
        imported: found.imported,
        total: found.rows.len(),
        ready: found.rows.len() - bad.len(),
        more: bad.len().saturating_sub(SHOWN),
        columns: found
            .columns
            .iter()
            .enumerate()
            .map(|(i, (h, f))| (h.clone(), example(i), f.unwrap_or("").to_owned()))
            .collect(),
        fields: FIELDS
            .iter()
            .map(|f| (f.0.to_owned(), f.1.to_owned()))
            .collect(),
        problems,
    }))
}

const RACE: &str = "Couldn't import this row. Try again";

/// Takes the locks and marks the changes that follow as source `import`. `employees::add` takes
/// the same Company lock, so no other add slips in under the limit.
async fn lock_for_adding(c: &mut PgConnection) -> sqlx::Result<()> {
    sqlx::query("select from company for update")
        .execute(&mut *c)
        .await?;
    sqlx::query("select set_config('app.change_source', 'import', true)")
        .execute(c)
        .await
        .map(|_| ())
}

/// Adds one checked row as an Employee, with its pay. None when it no longer passes, which only a
/// race we missed can cause, since the row was checked under the same lock.
async fn add_row(
    c: &mut PgConnection,
    user: &str,
    r: &Row,
    ctx: &Ctx,
) -> sqlx::Result<Option<String>> {
    let get = |k: &str| r.get(k).cloned().unwrap_or_default();
    #[expect(
        clippy::expect_used,
        reason = "the row passed check() before it's written"
    )]
    let start = day(&get("start_date"), ctx).expect("checked");
    let department = ctx
        .departments
        .iter()
        .find(|d| d.1.to_lowercase() == get("department").to_lowercase())
        .map_or(String::new(), |d| d.0.clone());
    let new = NewEmployee {
        first_name: get("first_name"),
        last_name: get("last_name"),
        work_email: get("work_email"),
        job_title: get("job_title"),
        department_id: department,
        manager_id: String::new(),
        start_date: date(&start, &ctx.date_format),
        employment_type: pick(&get("employment_type"), &EMPLOYMENT)
            .unwrap_or("")
            .to_owned(),
        pay: String::new(),
        pay_from: String::new(),
    };
    let Ok(id) = employees::add(c, user, new).await? else {
        return Ok(None);
    };
    if let Some(amount) = parse_amount(&get("pay"), &ctx.currency, &ctx.number_format) {
        let from = day(&get("pay_from"), ctx).unwrap_or(start);
        let frequency = pick(&get("pay_frequency"), &FREQUENCY).unwrap_or("monthly");
        if let Some(h) = employees::insert_rate(c, user, &id, amount, frequency, from).await? {
            employees::history(c, user, &id, h).await?;
        }
    }
    Ok(Some(id))
}

/// Links an added Employee to their manager, with its Field history.
async fn set_manager(c: &mut PgConnection, user: &str, id: &str, boss: String) -> sqlx::Result<()> {
    sqlx::query("update employee set manager_id = $2::uuid where id::text = $1")
        .bind(id)
        .bind(&boss)
        .execute(&mut *c)
        .await?;
    let change: Change = (
        "employee",
        id.to_owned(),
        "manager_id",
        None,
        Some(boss),
        false,
    );
    employees::history(c, user, id, vec![change]).await
}

/// Imports a job's valid rows as Employees, all in the caller's transaction with Field history
/// rows of source `import`, then links managers once every row is in. Error rows keep their
/// messages. Returns how many Employees were added, or `Err`: `denied`, `gone` (no such job) or
/// `done` (already imported, say by a second press of Import).
pub async fn run(
    c: &mut PgConnection,
    user: &str,
    job: &str,
) -> sqlx::Result<Result<usize, &'static str>> {
    if !allowed(c, user).await? {
        return Ok(Err("denied"));
    }
    // the lock makes a second press of Import wait, then find the job imported
    let status: Option<String> =
        sqlx::query_scalar("select status::text from import_job where id::text = $1 for update")
            .bind(job)
            .fetch_optional(&mut *c)
            .await?;
    match status.as_deref() {
        None => return Ok(Err("gone")),
        Some("imported") => return Ok(Err("done")),
        _ => {}
    }
    let Some(found) = load(c, job).await? else {
        return Ok(Err("gone"));
    };
    lock_for_adding(c).await?;
    let ctx = ctx(c).await?;
    let rows = found.by_field();
    let errors = check(&rows, &ctx);
    let get = |r: &Row, k: &str| r.get(k).cloned().unwrap_or_default();
    let (mut added, mut ids): (Vec<usize>, HashMap<String, String>) = (vec![], HashMap::new());
    let mut bad: Vec<(i32, String, String)> = vec![];
    for (i, r) in rows.iter().enumerate() {
        for (f, m) in &errors[i] {
            bad.push((found.rows[i].0, (*f).to_owned(), m.clone()));
        }
        if !errors[i].is_empty() {
            continue;
        }
        let Some(id) = add_row(c, user, r, &ctx).await? else {
            bad.push((found.rows[i].0, String::new(), RACE.into()));
            continue;
        };
        ids.insert(get(r, "work_email").to_lowercase(), id);
        added.push(i);
    }
    // managers last, so the order of the file doesn't matter
    for &i in &added {
        let m = get(&rows[i], "manager").to_lowercase();
        if m.is_empty() {
            continue;
        }
        #[expect(
            clippy::expect_used,
            reason = "check() refused a manager not in the file or the Company"
        )]
        let boss = ids
            .get(&m)
            .or_else(|| ctx.emails.get(&m))
            .expect("checked")
            .clone();
        let id = ids[&get(&rows[i], "work_email").to_lowercase()].clone();
        set_manager(c, user, &id, boss).await?;
    }
    let numbers: Vec<i32> = added.iter().map(|&i| found.rows[i].0).collect();
    let emp_ids: Vec<&str> = added
        .iter()
        .map(|&i| ids[&get(&rows[i], "work_email").to_lowercase()].as_str())
        .collect();
    sqlx::query(
        "update import_row r set employee_id = t.e::uuid
         from unnest($2::int[], $3::text[]) t (n, e) where r.job_id::text = $1 and r.row_number = t.n",
    )
    .bind(job)
    .bind(&numbers)
    .bind(&emp_ids)
    .execute(&mut *c)
    .await?;
    sqlx::query(
        "update import_row r set errors = e.errs from (
            select n, jsonb_agg(jsonb_build_object('field', f, 'message', m)) errs
            from unnest($2::int[], $3::text[], $4::text[]) t (n, f, m) group by n) e
         where r.job_id::text = $1 and r.row_number = e.n",
    )
    .bind(job)
    .bind(bad.iter().map(|b| b.0).collect::<Vec<_>>())
    .bind(bad.iter().map(|b| b.1.as_str()).collect::<Vec<_>>())
    .bind(bad.iter().map(|b| b.2.as_str()).collect::<Vec<_>>())
    .execute(&mut *c)
    .await?;
    sqlx::query("update import_job set status = 'imported' where id::text = $1")
        .bind(job)
        .execute(c)
        .await?;
    Ok(Ok(added.len()))
}

/// Each row's matched fields (key or "", one per column of the file) and its cells.
const MATCHED_CELLS: &str = "array(select coalesce(h->>'field', '')
        from jsonb_array_elements(j.header_matching) with ordinality t (h, o) order by o),
    array(select jsonb_array_elements_text(r.data))";

/// Which import rows are in the HR inbox: a finished import's rows that didn't become Employees.
const TO_FIX: &str = "j.status = 'imported' and r.employee_id is null and r.errors <> '[]'";

/// The HR inbox's item count for the rail (#104): imports with rows to fix. None for anyone
/// who may not import.
pub async fn to_fix_count(c: &mut PgConnection, user: &str) -> sqlx::Result<Option<i64>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "select count(distinct j.id) from import_row r join import_job j on j.id = r.job_id where {TO_FIX}"
    )))
    .fetch_one(c)
    .await
    .map(Some)
}

/// The HR inbox's import rows (#98): every row of a finished import that didn't become an
/// Employee, oldest import first, in one query. None for anyone who may not import.
pub async fn to_fix(c: &mut PgConnection, user: &str) -> sqlx::Result<Option<Vec<RowToFix>>> {
    if !allowed(c, user).await? {
        return Ok(None);
    }
    type R = (
        String,
        String,
        i32,
        Vec<String>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
    );
    let rows: Vec<R> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select j.id::text, j.filename, r.row_number, {MATCHED_CELLS},
                array(select e->>'field' from jsonb_array_elements(r.errors) e),
                array(select e->>'message' from jsonb_array_elements(r.errors) e)
         from import_row r join import_job j on j.id = r.job_id
         where {TO_FIX}
         order by j.created_at, j.id, r.row_number"
    )))
    .fetch_all(c)
    .await?;
    Ok(Some(
        rows.into_iter()
            .map(|(job, filename, row, matched, cells, fs, ms)| {
                let mut fields: Vec<(String, String, String, String)> = FIELDS
                    .iter()
                    .filter_map(|f| {
                        let i = matched.iter().position(|m| m == f.0)?;
                        let v = cells.get(i).map_or("", |v| v.trim()).to_owned();
                        Some((f.0.to_owned(), f.1.to_owned(), v, String::new()))
                    })
                    .collect();
                let mut other = vec![];
                for (f, m) in fs.into_iter().zip(ms) {
                    match fields.iter_mut().find(|x| x.0 == f) {
                        Some(x) if x.3.is_empty() => x.3 = m,
                        Some(x) => x.3 = format!("{}. {m}", x.3),
                        None => other.push(m),
                    }
                }
                // pay is Reveal (logged) (TRD §4): only a wrong one is shown, to be fixed
                if let Some(p) = fields.iter_mut().find(|f| f.0 == "pay" && f.3.is_empty()) {
                    p.2.clear();
                }
                let value = |k: &str| {
                    fields
                        .iter()
                        .find(|f| f.0 == k)
                        .map_or("", |f| f.2.as_str())
                };
                let who = format!("{} {}", value("first_name"), value("last_name"))
                    .trim()
                    .to_owned();
                RowToFix {
                    job,
                    filename,
                    row,
                    who,
                    fields,
                    other,
                }
            })
            .collect(),
    ))
}

/// Saves HR's corrections to one inbox row and checks it again, in the caller's transaction.
/// Valid, it becomes an Employee with Field history of source `import` and leaves the inbox:
/// `Ok(Some(id))`. Still invalid, the corrections and the new problems are kept: `Ok(None)`.
/// Only the file's matched columns take a value. `Err`: `denied`, or `gone` (no such row in a
/// finished import, or it was fixed already).
pub async fn fix(
    c: &mut PgConnection,
    user: &str,
    job: &str,
    row: i32,
    values: &BTreeMap<String, String>,
) -> sqlx::Result<Result<Option<String>, &'static str>> {
    if !allowed(c, user).await? {
        return Ok(Err("denied"));
    }
    // the lock makes a second submit wait, then find the row fixed
    let found: Option<(Vec<String>, Vec<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "select {MATCHED_CELLS}
         from import_row r join import_job j on j.id = r.job_id
         where r.job_id::text = $1 and r.row_number = $2
           and j.status = 'imported' and r.employee_id is null and r.errors <> '[]'
         for update of r"
    )))
    .bind(job)
    .bind(row)
    .fetch_optional(&mut *c)
    .await?;
    let Some((matched, mut cells)) = found else {
        return Ok(Err("gone"));
    };
    let mut r = Row::new();
    for (f, cell) in matched.iter().zip(cells.iter_mut()) {
        let Some(key) = FIELDS.iter().find(|x| x.0 == f).map(|x| x.0) else {
            continue;
        };
        // pay is shown blank (TRD §4), so blank means "keep what the file had"
        if let Some(v) = values
            .get(key)
            .filter(|v| key != "pay" || !v.trim().is_empty())
        {
            v.clone_into(cell);
        }
        r.insert(key, cell.trim().to_owned());
    }
    lock_for_adding(c).await?;
    let ctx = ctx(c).await?;
    let mut errors: Vec<(&str, String)> = check(std::slice::from_ref(&r), &ctx).remove(0);
    let mut id = None;
    if errors.is_empty() {
        id = add_row(c, user, &r, &ctx).await?;
        match (&id, r.get("manager").map(|m| m.to_lowercase())) {
            (None, _) => errors.push(("", RACE.into())),
            (Some(id), Some(m)) if !m.is_empty() => {
                #[expect(clippy::expect_used, reason = "check() refused an unknown manager")]
                let boss = ctx.emails.get(&m).expect("checked").clone();
                set_manager(c, user, id, boss).await?;
            }
            _ => {}
        }
    }
    sqlx::query(
        "update import_row set data = to_jsonb($3::text[]), employee_id = $4::uuid,
            errors = coalesce((select jsonb_agg(jsonb_build_object('field', f, 'message', m))
                               from unnest($5::text[], $6::text[]) t (f, m)), '[]')
         where job_id::text = $1 and row_number = $2",
    )
    .bind(job)
    .bind(row)
    .bind(&cells)
    .bind(&id)
    .bind(errors.iter().map(|e| e.0).collect::<Vec<_>>())
    .bind(errors.iter().map(|e| e.1.as_str()).collect::<Vec<_>>())
    .execute(c)
    .await?;
    Ok(Ok(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(Vec<String>, Vec<Vec<String>>), &'static str> {
        parse(s.as_bytes())
    }

    #[test]
    fn quotes_commas_and_line_breaks_stay_in_their_cell() {
        let (h, rows) = p("\u{feff}a,b\r\n\"x, \"\"y\"\"\",\"two\nlines\"\n\n3,4").unwrap();
        assert_eq!(h, ["a", "b"]);
        assert_eq!(rows, [["x, \"y\"", "two\nlines"], ["3", "4"]]);
    }

    #[test]
    fn the_separator_is_detected_and_short_rows_are_padded() {
        let (h, rows) = p("a;b;c\n1;\"2;3\"").unwrap();
        assert_eq!(
            (h.len(), rows),
            (3, vec![vec!["1".to_string(), "2;3".into(), "".into()]])
        );
        assert_eq!(p("a,b\n1,2").unwrap().0, ["a", "b"]);
    }

    #[test]
    fn a_bad_file_is_named() {
        assert_eq!(p("a,b\n\"1,2"), Err("csv"));
        assert_eq!(p("a,b\n"), Err("empty"));
        assert_eq!(p(""), Err("empty"));
        assert_eq!(parse(&[0xff, 0xfe, 0x00]), Err("type"));
        assert_eq!(parse(b"PK\x03\x04\0\0"), Err("type"));
        assert_eq!(parse(&vec![b'a'; MAX_BYTES + 1]), Err("size"));
        let many = format!("a\n{}", "x\n".repeat(MAX_ROWS + 1));
        assert_eq!(p(&many), Err("rows"));
        assert!(p(&format!("a\n{}", "x\n".repeat(MAX_ROWS))).is_ok());
    }

    #[test]
    fn headers_match_by_name_and_alias() {
        for (h, f) in [
            ("Work email", "work_email"),
            ("E-mail", "work_email"),
            (" Surname ", "last_name"),
            ("start_date", "start_date"),
            ("Reports to", "manager"),
        ] {
            assert_eq!(guess(h), Some(f), "{h}");
        }
        assert_eq!(guess("Notes"), None);
    }

    fn ctx() -> Ctx {
        Ctx {
            date_format: "DD/MM/YYYY".into(),
            number_format: "1,234.56".into(),
            currency: "USD".into(),
            departments: vec![("d1".into(), "Design".into())],
            emails: [("boss@x.co".to_owned(), "e1".to_owned())].into(),
        }
    }

    fn row(v: &[(&'static str, &str)]) -> Row {
        let mut r: Row = [
            ("first_name", "A"),
            ("last_name", "B"),
            ("start_date", "01/02/2026"),
            ("employment_type", "Full-time"),
        ]
        .into_iter()
        .map(|(k, v)| (k, v.to_owned()))
        .collect();
        r.extend(v.iter().map(|(k, v)| (*k, (*v).to_owned())));
        r
    }

    #[test]
    fn each_row_is_checked_on_its_own() {
        let rows = [
            row(&[
                ("work_email", "a@x.co"),
                ("manager", "boss@x.co"),
                ("pay", "3,900.00"),
                ("department", "design"),
            ]),
            row(&[("work_email", "A@x.co")]),    // same as row 2
            row(&[("work_email", "boss@x.co")]), // an employee has it
            row(&[("work_email", "c@x.co"), ("start_date", "31/02/2026")]),
            row(&[
                ("work_email", "d@x.co"),
                ("pay", "lots"),
                ("employment_type", "Chef"),
            ]),
            row(&[("work_email", "f@x.co"), ("manager", "nobody@x.co")]),
            row(&[
                ("work_email", "e@x.co"),
                ("manager", "a@x.co"),
                ("pay", "1"),
                ("pay_from", "2025-12-31"),
            ]),
            row(&[("first_name", ""), ("work_email", "")]),
        ];
        let got: Vec<Vec<&str>> = check(&rows, &ctx())
            .iter()
            .map(|e| e.iter().map(|x| x.0).collect())
            .collect();
        assert_eq!(
            got,
            [
                vec![],
                vec!["work_email"],
                vec!["work_email"],
                vec!["start_date"],
                vec!["employment_type", "pay"],
                vec!["manager"],
                vec!["pay_from"],
                vec!["first_name", "work_email"],
            ]
        );
    }

    #[test]
    fn rows_past_the_limit_fail_in_file_order() {
        let mut c = ctx();
        c.emails = (0..198)
            .map(|i| (format!("p{i}@x.co"), i.to_string()))
            .collect();
        let rows: Vec<Row> = (0..4)
            .map(|i| row(&[("work_email", &format!("n{i}@x.co"))]))
            .collect();
        let bad: Vec<bool> = check(&rows, &c).iter().map(|e| !e.is_empty()).collect();
        assert_eq!(bad, [false, false, true, true]);
    }

    #[test]
    fn a_manager_row_that_fails_takes_its_reports_with_it() {
        let rows = [
            row(&[("work_email", "a@x.co"), ("manager", "ghost@x.co")]),
            row(&[("work_email", "b@x.co"), ("manager", "a@x.co")]),
        ];
        let bad: Vec<bool> = check(&rows, &ctx()).iter().map(|e| !e.is_empty()).collect();
        assert_eq!(bad, [true, true]);
    }

    #[test]
    fn the_template_matches_every_field() {
        let (h, rows) = parse(template().as_bytes()).unwrap();
        assert_eq!(rows.len(), 1);
        let got: Vec<_> = h.iter().map(|x| guess(x).unwrap()).collect();
        assert_eq!(got, FIELDS.map(|f| f.0));
    }
}
