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

fn period(r: Readiness) -> impl IntoView + use<> {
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
    let data = Resource::new(
        move || q.read().get("m").unwrap_or_default(),
        payroll_readiness,
    );
    view! {
        <Title text="Payroll — HRMS"/>
        <Transition fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match data.await {
                    Ok(r) => period(r).into_any(),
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
    use super::{Readiness, Row};
    use crate::authorize::{Action, Target, actor, authorize};
    use crate::employees::{mask, per};
    use crate::leave::count;
    use sqlx::PgConnection;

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
}
