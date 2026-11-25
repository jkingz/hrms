//! People (M3): adding an Employee (S11, #67) and the profile that opens after (S9).
//! Server only.

use crate::auth::valid_email;
use crate::format::{date, parse_amount, parse_date};
use crate::{EMPLOYMENT, NewForm, Profile};
use sqlx::PgConnection;

/// The most current Employees a Company has (requirements: companies of up to 200).
pub const LIMIT: i64 = 200;
pub const FULL: &str = "Your company has 200 people, the most HRMS holds. Archive someone who has left to add another.";

/// What S11 needs: the Company's date format, number format and currency, its active
/// Departments and its current Employees (id, name), who can each be a Manager.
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
         where delete_after is null order by first_name, last_name",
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
                $2 = '' or exists (select from employee where id::text = $2 and delete_after is null)",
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
    let id: String = sqlx::query_scalar(
        "insert into employee (company_id, first_name, last_name, work_email, job_title,
                               department_id, manager_id, start_date, employment_type)
         select company_id, $2, $3, $4, nullif($5, ''), nullif($6, '')::uuid,
                nullif($7, '')::uuid, $8::date, $9::employment_type
         from app_user where id = $1::uuid
         returning id::text",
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
    let mut rows: Vec<(&str, String, &str, String)> = [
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
    .map(|(f, v)| ("employee", id.clone(), f, v.to_owned()))
    .collect();
    if let Some(Some(amount)) = amount {
        let pay_from = pay_from.expect("validated");
        let rate: String = sqlx::query_scalar(
            "insert into pay_rate (company_id, employee_id, amount, frequency, effective_date, created_by)
             select company_id, $2::uuid, $3::numeric, 'monthly', $4::date, id
             from app_user where id = $1::uuid
             returning id::text",
        )
        .bind(user)
        .bind(&id)
        .bind(&amount)
        .bind(&pay_from)
        .fetch_one(&mut *c)
        .await?;
        // shortcut: every salary is monthly (S11 says "per month"); a frequency choice comes with #71
        rows.extend([
            ("pay_rate", rate.clone(), "amount", amount),
            ("pay_rate", rate.clone(), "frequency", "monthly".to_owned()),
            ("pay_rate", rate, "effective_date", pay_from),
        ]);
    }
    let (entities, ids, fields, values): (Vec<_>, Vec<_>, Vec<_>, Vec<_>) =
        rows.into_iter()
            .fold(Default::default(), |mut a, (e, i, f, v)| {
                a.0.push(e);
                a.1.push(i);
                a.2.push(f);
                a.3.push(v);
                a
            });
    sqlx::query(
        "insert into field_change (company_id, employee_id, entity, entity_id, field, new_value,
                                   source, changed_by, changed_by_name)
         select u.company_id, $2::uuid, f.entity, f.entity_id::uuid, f.field, f.new,
                'manual', u.id, e.first_name || ' ' || e.last_name
         from app_user u left join employee e on e.id = u.employee_id,
              unnest($3::text[], $4::text[], $5::text[], $6::text[]) as f (entity, entity_id, field, new)
         where u.id = $1::uuid",
    )
    .bind(user)
    .bind(&id)
    .bind(entities)
    .bind(ids)
    .bind(fields)
    .bind(values)
    .execute(c)
    .await?;
    Ok(Ok(id))
}

/// A current Employee's basic profile and their Manager's id (for `authorize`), or None when
/// there is no such Employee in this Company.
pub async fn profile(
    c: &mut PgConnection,
    id: &str,
) -> sqlx::Result<Option<(Option<String>, Profile)>> {
    type Row = (
        Option<String>,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        String,
    );
    let row: Option<Row> = sqlx::query_as(
        "select e.manager_id::text, e.first_name || ' ' || e.last_name, e.work_email::text,
                e.job_title, d.name, m.first_name || ' ' || m.last_name, e.start_date::text,
                e.employment_type::text, co.date_format
         from employee e
         join company co on co.id = e.company_id
         left join department d on d.id = e.department_id
         left join employee m on m.id = e.manager_id
         where e.id::text = $1 and e.delete_after is null",
    )
    .bind(id)
    .fetch_optional(c)
    .await?;
    Ok(row.map(
        |(manager_id, name, email, title, dept, manager, start, kind, df)| {
            let kind = kind.map(|k| {
                EMPLOYMENT
                    .iter()
                    .find(|(t, _)| *t == k)
                    .map_or(k.clone(), |(_, label)| (*label).to_owned())
            });
            (
                manager_id,
                (name, email, title, dept, manager, date(&start, &df), kind),
            )
        },
    ))
}

/// S8: every Employee in the Company with their Employment status, read from their dates
/// in the Company's time zone (TRD §9), in one query (§13), ordered by name.
pub async fn directory(c: &mut PgConnection) -> sqlx::Result<Vec<crate::Person>> {
    sqlx::query_as(
        "select e.id::text, e.first_name || ' ' || e.last_name, e.work_email::text, e.job_title,
                d.name, m.first_name || ' ' || m.last_name,
                case when e.end_date < t.today then 'archived'
                     when e.end_date is not null then 'leaving'
                     when e.start_date > t.today then 'upcoming'
                     else 'employed' end
         from employee e
         join company co on co.id = e.company_id
         cross join lateral (select (now() at time zone co.time_zone)::date as today) t
         left join department d on d.id = e.department_id
         left join employee m on m.id = e.manager_id
         order by e.first_name, e.last_name",
    )
    .fetch_all(c)
    .await
}
