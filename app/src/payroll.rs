//! S16 Payroll readiness (#189, TRD §7): the rows a Pay period's Export would hold, with what
//! to fix first. Plain links, so it works without JavaScript.

use crate::leave::{MONTH_NAMES, count, days};
use crate::{Failed, INTERNAL, Skeleton, failure, format, hr_page, signed_in};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, Serialize};

/// One Employee's row. Pay and bank values stay on the server: only masks and dates are here.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub job_title: Option<String>,
    /// How the rate in force at period end is paid ("a month"); None with no Pay on record.
    pub pay: Option<String>,
    /// The effective dates of pay changes inside the Pay period.
    pub pay_changes: Vec<String>,
    /// The bank account number's mask; None when there is none.
    pub bank: Option<String>,
    /// First day, when it falls in the Pay period.
    pub starter: Option<String>,
    /// Last day, when it falls in the Pay period.
    pub leaver: Option<String>,
    /// Unpaid days of approved leave inside the Pay period.
    pub unpaid_days: f64,
    /// Ids of leave requests still pending that touch the Pay period.
    pub pending_leave: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Readiness {
    /// The Pay period's first day, ISO.
    pub month: String,
    pub date_format: String,
    pub number_format: String,
    pub rows: Vec<Row>,
}

/// S16 for `month` (`YYYY-MM`, "" for this one).
#[server]
pub async fn payroll_readiness(
    #[server(default)] month: String,
) -> Result<Readiness, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| store::readiness(c, &user, &month).await)
        .await
        .map_err(|e| crate::internal("payroll readiness", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Only an HR admin can see payroll."))
}

#[cfg(feature = "ssr")]
/// The export's columns. Column mapping (#191) will replace these defaults.
const HEADERS: [&str; 16] = [
    "Name",
    "Job title",
    "Pay",
    "Paid",
    "Old pay",
    "New pay",
    "New pay from",
    "Starts",
    "Leaves",
    "Unpaid days",
    "Bank account name",
    "Bank",
    "Bank account number",
    "Bank routing code",
    "National ID",
    "Tax ID",
];

#[cfg(feature = "ssr")]
/// RFC 4180 with a byte-order mark, so Excel reads it as UTF-8 (TRD §7).
pub fn csv(rows: &[Vec<String>]) -> String {
    let line = |cells: Vec<String>| cells.join(",") + "\r\n";
    let mut out = String::from('\u{feff}');
    out += &line(HEADERS.map(crate::settings::csv_cell).to_vec());
    for r in rows {
        out += &line(r.iter().map(|v| crate::settings::csv_cell(v)).collect());
    }
    out
}

/// What must be fixed before exporting, each as (what's wrong, where to fix it).
fn flags(rows: &[Row]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for r in rows {
        if r.pay.is_none() {
            let text = format!("{} has no pay on record", r.name);
            out.push((text, format!("/people/{}?edit=pay", r.id)));
        }
        if r.bank.is_none() {
            let text = format!("{} has no bank account", r.name);
            out.push((text, format!("/people/{}?edit=bank", r.id)));
        }
        for id in &r.pending_leave {
            let text = format!("{} has leave waiting for a decision", r.name);
            out.push((text, format!("/leave/requests/{id}")));
        }
    }
    out
}

const CARD: &str = "grid content-start gap-2 rounded-lg border border-line bg-surface p-4";
const TAG: &str =
    "inline-block rounded-sm bg-surface-muted px-1.5 py-0.5 text-xs font-medium text-ink-2";
const TD: &str = "border-t border-line-2 px-4 py-2.5 align-top max-md:border-0 max-md:p-0";
const CHANGED: &str = " bg-action-tint";
const MISSING: &str = " bg-pending-tint font-semibold text-pending";
/// A column's name beside its value, once the table is a list of cards on a phone.
const CELL_LABEL: &str = "text-ink-3 md:hidden";

/// A masked value, named as S9 names it: "Hidden", with its last 4 when it shows them.
fn mask(m: String) -> impl IntoView {
    let hidden = m.strip_prefix("•••• ").map_or("Hidden".to_owned(), |tail| {
        format!("Hidden, ends in {tail}")
    });
    view! { <span class="mask" role="img" aria-label=hidden>{m}</span> }
}

fn table(r: &Readiness) -> impl IntoView + use<> {
    let (dates, numbers) = (r.date_format.clone(), r.number_format.clone());
    let rows = r
        .rows
        .iter()
        .map(|p| {
            let unpaid = p.unpaid_days > 0.0;
            let tags = [
                (!p.pay_changes.is_empty()).then_some("Pay change"),
                p.starter.is_some().then_some("Starter"),
                p.leaver.is_some().then_some("Leaver"),
                unpaid.then_some("Unpaid leave"),
            ]
            .into_iter()
            .flatten()
            .map(|t| view! { <span class=TAG>{t}</span> })
            .collect_view();
            let changes = p
                .pay_changes
                .iter()
                .map(|d| format!("New rate from {}", format::date(d, &dates)))
                .map(|t| view! { <span class="block text-xs md:whitespace-nowrap">{t}</span> })
                .collect_view();
            let pay = match &p.pay {
                Some(per) => {
                    view! { {mask("••••".to_owned())}" "{per.clone()} }.into_any()
                }
                None => "Missing".into_any(),
            };
            let bank = match &p.bank {
                Some(m) => mask(m.clone()).into_any(),
                None => "Missing".into_any(),
            };
            let pay_class = match (&p.pay, p.pay_changes.is_empty()) {
                (None, _) => MISSING,
                (_, false) => CHANGED,
                _ => "",
            };
            let status = match (&p.starter, &p.leaver) {
                (_, Some(d)) => format!("Leaving {}", format::date(d, &dates)),
                (Some(d), None) => format!("Starts {}", format::date(d, &dates)),
                (None, None) => "Employed".to_owned(),
            };
            let moved = if p.starter.is_some() || p.leaver.is_some() {
                CHANGED
            } else {
                ""
            };
            view! {
                <tr class="max-md:grid max-md:gap-1 max-md:border-t max-md:border-line-2 max-md:px-4 max-md:py-3 max-md:first:border-t-0" role="row">
                    <th scope="row" class=format!("{TD} text-left font-normal") role="rowheader">
                        <a class="block font-medium text-ink no-underline hover:text-action max-md:py-1.5" href=format!("/people/{}", p.id)>{p.name.clone()}</a>
                        {p.job_title.clone().map(|t| view! { <span class="block text-xs text-ink-3">{t}</span> })}
                        <span class="flex flex-wrap gap-1">{tags}</span>
                    </th>
                    <td class=format!("{TD}{pay_class}") role="cell">
                        <span class=CELL_LABEL>"Pay "</span>{pay}{changes}
                    </td>
                    <td class=format!("{TD}{}", if p.bank.is_none() { MISSING } else { "" }) role="cell">
                        <span class=CELL_LABEL>"Bank account "</span>
                        {bank}
                    </td>
                    <td class=format!("{TD}{moved}") role="cell">
                        <span class=CELL_LABEL>"Status "</span><span class="md:whitespace-nowrap">{status}</span>
                    </td>
                    <td class=format!("{TD}{}", if unpaid { CHANGED } else { "" }) role="cell">
                        <span class=CELL_LABEL>"Unpaid days "</span>{days(p.unpaid_days, &numbers)}
                    </td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <div class="overflow-hidden rounded-lg border border-line bg-surface">
            <table class="w-full border-collapse text-sm max-md:block" role="table" aria-label="Rows">
                <thead class="max-md:sr-only" role="rowgroup">
                    <tr class="bg-bg text-left text-ink-2" role="row">
                        {["Person", "Pay", "Bank account", "Status", "Unpaid days"]
                            .map(|h| view! { <th scope="col" class="px-4 py-2.5 font-medium" role="columnheader">{h}</th> })
                            .collect_view()}
                    </tr>
                </thead>
                <tbody class="max-md:block" role="rowgroup">{rows}</tbody>
            </table>
        </div>
    }
}

fn period(r: Readiness, confirm: bool) -> impl IntoView + use<> {
    let first = count::day_number(&r.month).unwrap_or_default();
    let (y, m, _) = count::civil(first);
    let month_name = MONTH_NAMES[(m - 1) as usize];
    let title = format!("{month_name} {y}");
    let link = |day: i64| {
        let (y, m, _) = count::civil(day);
        format!("/payroll?m={y:04}-{m:02}")
    };
    let header = view! {
        <h1 class="text-xl font-semibold text-ink">"Payroll"</h1>
        <nav aria-label="Pay period" class="flex items-center gap-2">
            <a class="btn" href=link(first - 1) aria-label="Previous month">"‹"</a>
            <h2 class="min-w-36 text-center text-md font-semibold text-ink">{title.clone()}</h2>
            <a class="btn" href=link(first + count::month_length(y, m)) aria-label="Next month">"›"</a>
        </nav>
    };
    if r.rows.is_empty() {
        return view! {
            {header}
            <div class="grid justify-items-start gap-3 rounded-lg border border-line bg-surface p-6">
                <p class="text-ink-2">{format!("No one works here in {title}. Choose another month, or add an employee.")}</p>
                <a class="btn" href="/people/new">"Add employee"</a>
            </div>
        }
        .into_any();
    }
    let flags = flags(&r.rows);
    let m = r.month[..7].to_owned();
    let export = match (flags.is_empty(), confirm) {
        (true, _) => {
            view! { <a class="btn" href=format!("/payroll.csv?m={m}") download=format!("payroll-{m}.csv")>"Export CSV"</a> }.into_any()
        }
        (false, false) => {
            view! { <a class="btn" href=format!("/payroll?m={m}&confirm=1")>"Export CSV"</a> }
                .into_any()
        }
        (false, true) => {
            let items = flags
                .iter()
                .map(|(text, _)| view! { <li>{text.clone()}</li> })
                .collect_view();
            view! {
                <section class=CARD aria-labelledby="confirm-h">
                    <h3 id="confirm-h" class="text-sm font-medium text-ink-3">"Export with things left to fix?"</h3>
                    <ul class="grid list-disc gap-1 pl-5 text-sm">{items}</ul>
                    <p class="text-sm text-ink-2">"These are saved with the Export."</p>
                    <div class="flex flex-wrap gap-2">
                        <a class="btn" href=format!("/payroll.csv?m={m}&confirm=1") download=format!("payroll-{m}.csv")>"Export anyway"</a>
                        <a class="btn" href=format!("/payroll?m={m}")>"Cancel"</a>
                    </div>
                </section>
            }
            .into_any()
        }
    };
    let tally = |f: fn(&Row) -> bool| r.rows.iter().filter(|p| f(p)).count();
    let counts = [
        ("Pay changes", tally(|p| !p.pay_changes.is_empty())),
        ("Starters", tally(|p| p.starter.is_some())),
        ("Leavers", tally(|p| p.leaver.is_some())),
        ("Unpaid leave", tally(|p| p.unpaid_days > 0.0)),
    ];
    let unchanged = counts.iter().all(|c| c.1 == 0);
    let to_fix = if flags.is_empty() {
        view! { <p class="text-sm text-ink-2">"Nothing to fix."</p> }.into_any()
    } else {
        let items = flags
            .into_iter()
            .map(|(text, href)| view! { <li><a class="link max-md:inline-block max-md:py-2.5" href=href>{text}</a></li> })
            .collect_view();
        view! { <ul class="grid gap-1 text-sm">{items}</ul> }.into_any()
    };
    let changes = counts
        .map(|(name, n)| view! { <dt class="text-ink-2">{name}</dt><dd class="font-semibold text-ink">{n}</dd> })
        .collect_view();
    view! {
        {header}
        {export}
        <div class="grid gap-3 md:grid-cols-2">
            <section class=CARD aria-labelledby="fix-h">
                <h3 id="fix-h" class="text-sm font-medium text-ink-3">"To fix"</h3>
                {to_fix}
            </section>
            <section class=CARD aria-labelledby="changes-h">
                <h3 id="changes-h" class="text-sm font-medium text-ink-3">"Changes"</h3>
                {unchanged.then(|| view! { <p class="text-sm font-medium text-ink">{format!("Nothing changed in {month_name}")}</p> })}
                <dl class="grid grid-cols-[1fr_auto] gap-1 text-sm">{changes}</dl>
            </section>
        </div>
        <p class="text-sm text-ink-2">{format!("Rows: {}. Pay and bank values are masked.", r.rows.len())}</p>
        {table(&r)}
    }
    .into_any()
}

/// S16 at `/payroll`: `?m=YYYY-MM` picks the Pay period.
#[component]
pub fn Payroll() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let q = use_query_map();
    let confirm = move || q.read().get("confirm").is_some();
    let data = Resource::new(
        move || q.read().get("m").unwrap_or_default(),
        payroll_readiness,
    );
    view! {
        <Title text="Payroll — HRMS"/>
        <Transition fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match data.await {
                    Ok(r) => period(r, confirm()).into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| data.refetch() page=true/> }.into_any()
                    }
                };
                hr_page(me.await, page)
            })}
        </Transition>
    }
}

#[cfg(feature = "ssr")]
pub mod store {
    use super::{Readiness, Row, csv, flags};
    use crate::authorize::{Action, Target, actor, authorize};
    use crate::employees::{mask, per};
    use crate::leave::count;
    use sqlx::PgConnection;

    /// The 16 export cells of one Employee, in `HEADERS` order.
    struct FullRow([Option<String>; 16]);

    impl<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> for FullRow {
        fn from_row(r: &'r sqlx::postgres::PgRow) -> sqlx::Result<Self> {
            use sqlx::Row;
            let mut cells: [Option<String>; 16] = Default::default();
            for (i, c) in cells.iter_mut().enumerate() {
                *c = r.try_get(i)?;
            }
            Ok(Self(cells))
        }
    }

    type RowSql = (
        String,
        String,
        Option<String>,
        Option<String>,
        Vec<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        f64,
        Vec<String>,
    );

    /// S16 for `month` (`YYYY-MM`, else this one in the Company's time zone): everyone employed
    /// on any day of it, archived or not. None unless `user` may export payroll.
    pub async fn readiness(
        c: &mut PgConnection,
        user: &str,
        month: &str,
    ) -> sqlx::Result<Option<Readiness>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::PayrollExport, &Target::Company).is_err() {
            return Ok(None);
        }
        let (today, date_format, number_format): (String, String, String) = sqlx::query_as(
            "select (now() at time zone time_zone)::date::text, date_format, number_format
             from company",
        )
        .fetch_one(&mut *c)
        .await?;
        let asked = format!("{month}-01");
        let first = if month.len() == 7 && count::day_number(&asked).is_some() {
            asked
        } else {
            format!("{}-01", &today[..7])
        };
        let rows: Vec<RowSql> = sqlx::query_as(
            "select e.id::text, e.first_name || ' ' || e.last_name, e.job_title,
                    (select r.frequency::text from pay_rate r
                     where r.employee_id = e.id and r.effective_date <= p.last
                     order by r.effective_date desc limit 1),
                    array(select h.effective_date::text from (
                              select effective_date, (amount, frequency) as now,
                                     lag((amount, frequency)) over (order by effective_date) as was
                              from pay_rate where employee_id = e.id) h
                          where h.effective_date between p.first and p.last
                            and h.was is not null and h.was <> h.now
                          order by h.effective_date),
                    nullif(s.bank_account_number, ''),
                    case when e.start_date >= p.first then e.start_date::text end,
                    case when e.end_date <= p.last then e.end_date::text end,
                    (select coalesce(sum(m.unpaid_days), 0)::float8
                     from leave_request r join leave_request_month m on m.request_id = r.id
                     where r.employee_id = e.id and r.status = 'approved' and m.month = p.first),
                    array(select r.id::text from leave_request r
                          where r.employee_id = e.id and r.status = 'pending'
                            and r.start_date <= p.last and r.end_date >= p.first
                          order by r.start_date)
             from employee e
             cross join (select $1::date as first,
                                ($1::date + interval '1 month - 1 day')::date as last) p
             left join employee_sensitive s on s.employee_id = e.id
             where e.start_date <= p.last and (e.end_date is null or e.end_date >= p.first)
             order by e.first_name, e.last_name",
        )
        .bind(&first)
        .fetch_all(c)
        .await?;
        let rows =
            rows.into_iter()
                .map(|r| {
                    let (
                        id,
                        name,
                        job_title,
                        pay,
                        pay_changes,
                        bank,
                        starter,
                        leaver,
                        unpaid,
                        pending,
                    ) = r;
                    Row {
                        id,
                        name,
                        job_title,
                        pay: pay.map(|f| per(&f).to_owned()),
                        pay_changes,
                        bank: bank.map(|v| mask("bank_account_number", &v)),
                        starter,
                        leaver,
                        unpaid_days: unpaid,
                        pending_leave: pending,
                    }
                })
                .collect();
        Ok(Some(Readiness {
            month: first,
            date_format,
            number_format,
            rows,
        }))
    }

    pub enum Export {
        /// Flags are unresolved and the person hasn't confirmed yet.
        Confirm,
        /// The Pay period (`YYYY-MM`) and its file.
        File(String, String),
    }

    /// S16's Export: the CSV for `month`, saved with its columns, rows and the flags confirmed,
    /// and logged as a reveal before it is returned. None unless `user` may export payroll.
    pub async fn export(
        c: &mut PgConnection,
        user: &str,
        month: &str,
        confirmed: bool,
    ) -> sqlx::Result<Option<Export>> {
        let Some(r) = readiness(c, user, month).await? else {
            return Ok(None);
        };
        let flags = flags(&r.rows);
        if !flags.is_empty() && !confirmed {
            return Ok(Some(Export::Confirm));
        }
        let rows = sqlx::query_as::<_, FullRow>(
            "select e.first_name || ' ' || e.last_name, e.job_title,
                    cur.amount, cur.frequency, chg.was, chg.now, chg.on_date,
                    case when e.start_date >= p.first then e.start_date::text end,
                    case when e.end_date <= p.last then e.end_date::text end,
                    (select coalesce(sum(m.unpaid_days), 0)::text
                     from leave_request r join leave_request_month m on m.request_id = r.id
                     where r.employee_id = e.id and r.status = 'approved' and m.month = p.first),
                    s.bank_account_name, s.bank_name, s.bank_account_number, s.bank_routing_code,
                    s.national_id, s.tax_id
             from employee e
             cross join (select $1::date as first,
                                ($1::date + interval '1 month - 1 day')::date as last) p
             left join employee_sensitive s on s.employee_id = e.id
             left join lateral (select r.amount::text as amount, r.frequency::text as frequency
                                from pay_rate r
                                where r.employee_id = e.id and r.effective_date <= p.last
                                order by r.effective_date desc limit 1) cur on true
             left join lateral (select h.was::text, h.amount::text as now, h.effective_date::text as on_date
                                from (select amount, frequency, effective_date,
                                             lag(amount) over w as was, lag(frequency) over w as was_f
                                      from pay_rate where employee_id = e.id
                                      window w as (order by effective_date)) h
                                where h.effective_date between p.first and p.last
                                  and h.was is not null
                                  and (h.was, h.was_f) is distinct from (h.amount, h.frequency)
                                order by h.effective_date desc limit 1) chg on true
             where e.start_date <= p.last and (e.end_date is null or e.end_date >= p.first)
             order by e.first_name, e.last_name",
        )
        .bind(&r.month)
        .fetch_all(&mut *c)
        .await?;
        let (dates, numbers) = (&r.date_format, &r.number_format);
        let table: Vec<Vec<String>> = rows
            .into_iter()
            .map(|FullRow(row)| {
                row.into_iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let v = v.unwrap_or_default();
                        match i {
                            2 | 4 | 5 | 9 if !v.is_empty() => crate::format::number(&v, numbers),
                            6..=8 if !v.is_empty() => crate::format::date(&v, dates),
                            _ => v,
                        }
                    })
                    .collect()
            })
            .collect();
        // JSON is built in SQL from flat text arrays, so the app needs no JSON crate
        let saved: String = sqlx::query_scalar(
            "insert into payroll_export (company_id, period_start, period_end, exported_by,
                                         columns, rows, flags_ignored)
             select u.company_id, $2::date, ($2::date + interval '1 month - 1 day')::date, u.id,
                    to_jsonb($3::text[]),
                    (select coalesce(jsonb_agg(to_jsonb(($4::text[])[i * 16 + 1 : i * 16 + 16]) order by i), '[]')
                     from generate_series(0, cardinality($4::text[]) / 16 - 1) i),
                    to_jsonb($5::text[])
             from app_user u where u.id = $1::uuid
             returning id::text",
        )
        .bind(user)
        .bind(&r.month)
        .bind(super::HEADERS.to_vec())
        .bind(table.concat())
        .bind(flags.iter().map(|f| f.0.clone()).collect::<Vec<_>>())
        .fetch_one(&mut *c)
        .await?;
        for sql in [
            "insert into field_change (company_id, entity, entity_id, field, new_value, source,
                                       changed_by, changed_by_name)
             select x.company_id, 'payroll_export', x.id, 'exported', to_char(x.period_start, 'YYYY-MM'),
                    'manual', u.id, coalesce(e.first_name || ' ' || e.last_name, u.email::text)
             from payroll_export x join app_user u on u.id = x.exported_by
             left join employee e on e.id = u.employee_id
             where x.id = $1::uuid",
            "insert into sensitive_view (company_id, field, viewed_by, viewed_by_name)
             select x.company_id, 'payroll_export', u.id,
                    coalesce(e.first_name || ' ' || e.last_name, u.email::text)
             from payroll_export x join app_user u on u.id = x.exported_by
             left join employee e on e.id = u.employee_id
             where x.id = $1::uuid",
        ] {
            sqlx::query(sql).bind(&saved).execute(&mut *c).await?;
        }
        Ok(Some(Export::File(r.month[..7].to_owned(), csv(&table))))
    }
}

#[cfg(all(test, feature = "ssr"))]
mod csv_tests {
    #[test]
    fn rfc_4180_with_a_bom_and_formulas_defused() {
        let row = |v: &str| {
            let mut r = vec!["x".to_owned(); 16];
            r[0] = v.to_owned();
            r
        };
        let rows = [
            "=1+1",
            "+1",
            "-1",
            "@SUM(A1)",
            "\tx",
            "\rx",
            "Lee, \"Jo\"\nB",
        ]
        .map(row);
        let out = super::csv(&rows);
        assert!(out.starts_with('\u{feff}'));
        assert!(
            out.lines()
                .next()
                .unwrap()
                .starts_with("\u{feff}\"Name\",\"Job title\"")
        );
        for want in [
            "\"'=1+1\"",
            "\"'+1\"",
            "\"'-1\"",
            "\"'@SUM(A1)\"",
            "\"'\tx\"",
            "\"'\rx\"",
            "\"Lee, \"\"Jo\"\"\nB\"",
        ] {
            assert!(out.contains(want), "{want:?} in {out:?}");
        }
        assert!(out.ends_with("\r\n"));
    }
}
