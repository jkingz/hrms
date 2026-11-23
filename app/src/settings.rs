//! Company settings (S4, S19): the Company's name, formats and retention. Server only.

use crate::format::{CURRENCIES, DATE_FORMATS, NUMBER_FORMATS};
use sqlx::PgConnection;

/// Name, currency, date format, number format, retention in months.
pub type Company = (String, String, String, String, i32);

pub async fn company(c: &mut PgConnection) -> sqlx::Result<Company> {
    sqlx::query_as(
        "select name, currency::text, date_format, number_format, retention_months from company",
    )
    .fetch_one(c)
    .await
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
    let (name, currency, date_format, number_format, retention) = &new;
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
    } else {
        None
    };
    if let Some(field) = invalid {
        return Ok(Err(field));
    }
    // locked, so two saves at once can't both diff against the same old values
    let old: Company = sqlx::query_as(
        "select name, currency::text, date_format, number_format, retention_months from company for update",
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
                            retention_months = $5",
    )
    .bind(name)
    .bind(currency)
    .bind(date_format)
    .bind(number_format)
    .bind(retention)
    .execute(&mut *c)
    .await?;
    sqlx::query(
        "insert into field_change (company_id, entity, entity_id, field, old_value, new_value,
                                   source, changed_by, changed_by_name)
         select u.company_id, 'company', u.company_id, f.field, f.old, f.new, 'manual', u.id,
                e.first_name || ' ' || e.last_name
         from app_user u left join employee e on e.id = u.employee_id,
              unnest($2::text[], $3::text[], $4::text[]) as f (field, old, new)
         where u.id = $1::uuid",
    )
    .bind(user)
    .bind(&fields)
    .bind(&olds)
    .bind(&news)
    .execute(c)
    .await?;
    Ok(Ok(()))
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
);

pub async fn setup(c: &mut PgConnection, user: &str) -> sqlx::Result<Setup> {
    sqlx::query_as(
        "select c.name, c.currency::text, c.date_format, c.retention_months,
                (select case when f.changed_by = $1::uuid then 'You' else f.changed_by_name end
                 from field_change f where f.entity = 'company' order by f.id desc limit 1),
                (select f.changed_at::date::text
                 from field_change f where f.entity = 'company' order by f.id desc limit 1),
                exists (select from leave_type where archived_at is null),
                exists (select from holiday
                        where extract(year from day) = extract(year from current_date))
         from company c",
    )
    .bind(user)
    .fetch_one(c)
    .await
}
