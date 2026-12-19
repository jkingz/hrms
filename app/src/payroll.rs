//! S16 Payroll readiness (#189, TRD §7): the rows a Pay period's Export would hold, with what
//! to fix first. Plain links, so it works without JavaScript.

use crate::leave::{MONTH_NAMES, count, days};
use crate::{Alert, Failed, INPUT, INTERNAL, Skeleton, failure, format, hr_page, signed_in};
use leptos::form::ActionForm;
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
    /// The cells that differ from the last Export; empty with none to compare.
    pub changes: Vec<Change>,
    /// Not in the last Export at all.
    pub is_new: bool,
    /// The effective dates of Back-dated adjustments this period's Export carries as lines.
    pub back_dated: Vec<String>,
    /// Left before the Pay period: listed only for an adjustment.
    pub gone: bool,
}

/// A cell of the Export that differs from the last Export. `old` and `new` are None for pay,
/// bank and ID values, which stay on the server.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    /// The field's key in `FIELDS`.
    pub field: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

/// What S16 compares the Pay period with: the latest Export of it, else the latest of an
/// earlier one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Baseline {
    /// That Export's Pay period, `YYYY-MM`.
    pub month: String,
    /// The day it was made, ISO.
    pub on: String,
    /// It is an Export of this very Pay period.
    pub same_period: bool,
}

/// The S16 table cell a field is shown in.
pub fn group(field: &str) -> &'static str {
    match field {
        "name" | "job_title" => "Person",
        "pay" | "paid" | "old_pay" | "new_pay" | "new_pay_from" => "Pay",
        "starts" | "leaves" => "Status",
        "unpaid_days" => "Unpaid days",
        _ => "Bank account",
    }
}

/// The cells a row changed in, each once.
pub fn groups(changes: &[Change]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for c in changes {
        let g = group(&c.field);
        if !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// "2026-11" as "November 2026".
pub fn month_title(month: &str) -> String {
    let (y, m) = month.split_once('-').unwrap_or_default();
    let name = m
        .parse::<usize>()
        .ok()
        .and_then(|m| MONTH_NAMES.get(m.wrapping_sub(1)));
    format!("{} {y}", name.unwrap_or(&""))
}

/// Pay, bank and ID cells, by index in `FIELDS`: never shown on screen.
pub fn is_sensitive(i: usize) -> bool {
    matches!(i, 2 | 4 | 5 | 10..=15)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Readiness {
    /// The Pay period's first day, ISO.
    pub month: String,
    pub date_format: String,
    pub number_format: String,
    /// Whether the Company has saved a Column mapping; the first Export asks for one.
    pub mapped: bool,
    /// The Export the rows were compared with, if there is one.
    pub base: Option<Baseline>,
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

/// What an Export can hold, in the order of a row's cells: (key saved in the mapping, default header).
pub const FIELDS: [(&str, &str); 16] = [
    ("name", "Name"),
    ("job_title", "Job title"),
    ("pay", "Pay"),
    ("paid", "Paid"),
    ("old_pay", "Old pay"),
    ("new_pay", "New pay"),
    ("new_pay_from", "New pay from"),
    ("starts", "Starts"),
    ("leaves", "Leaves"),
    ("unpaid_days", "Unpaid days"),
    ("bank_account_name", "Bank account name"),
    ("bank", "Bank"),
    ("bank_account_number", "Bank account number"),
    ("bank_routing_code", "Bank routing code"),
    ("national_id", "National ID"),
    ("tax_id", "Tax ID"),
];

/// A Column mapping: (field key, header) in file order.
pub type Mapping = Vec<(String, String)>;

pub fn default_mapping() -> Mapping {
    FIELDS.map(|(k, h)| (k.to_owned(), h.to_owned())).to_vec()
}

/// One line of S17's form. `include` is `Some` when ticked; `position` is typed by HR.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnRow {
    pub source: String,
    pub header: String,
    pub position: String,
    pub include: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Columns {
    /// `YYYY-MM`, for the way back to S16.
    pub month: String,
    /// False until the first save: S17 then shows the default.
    pub saved: bool,
    pub rows: Vec<ColumnRow>,
    /// The first row of the Export as the mapping would write it: (header, value), pay, bank
    /// and ID values masked.
    pub preview: Vec<(String, String)>,
}

/// The form's lines: the mapped fields in order, ticked, then the rest unticked.
fn form_rows(map: &[(String, String)]) -> Vec<ColumnRow> {
    let row = |i: usize, (k, h): &(String, String), on: bool| ColumnRow {
        source: k.clone(),
        header: h.clone(),
        position: (i + 1).to_string(),
        include: on.then(|| "on".to_owned()),
    };
    let rest = default_mapping()
        .into_iter()
        .filter(|(k, _)| !map.iter().any(|m| m.0 == *k));
    let all = map
        .iter()
        .cloned()
        .map(|m| (m, true))
        .chain(rest.map(|m| (m, false)));
    all.enumerate().map(|(i, (m, on))| row(i, &m, on)).collect()
}

/// The ticked lines, in the order of their positions (a blank or bad one goes last), with
/// headers trimmed.
fn ordered(rows: &[ColumnRow]) -> Mapping {
    let mut on: Vec<&ColumnRow> = rows.iter().filter(|r| r.include.is_some()).collect();
    on.sort_by_key(|r| r.position.trim().parse::<u32>().unwrap_or(u32::MAX));
    on.into_iter()
        .map(|r| (r.source.clone(), r.header.trim().to_owned()))
        .collect()
}

/// One cell of the preview row: pay, bank and ID values are never filled in.
// shortcut: "Paid" shows how pay is paid ("a month"), not the file's raw frequency.
fn preview_cell(p: &Row, i: usize, r: &Readiness) -> String {
    let date = |d: &str| format::date(d, &r.date_format);
    match i {
        0 => p.name.clone(),
        1 => p.job_title.clone().unwrap_or_default(),
        3 => p.pay.clone().unwrap_or_default(),
        6 => p.pay_changes.first().map(|d| date(d)).unwrap_or_default(),
        7 => p.starter.as_deref().map(date).unwrap_or_default(),
        8 => p.leaver.as_deref().map(date).unwrap_or_default(),
        9 => days(p.unpaid_days, &r.number_format),
        _ => "••••".to_owned(),
    }
}

fn preview(r: &Readiness, map: &[(String, String)]) -> Vec<(String, String)> {
    map.iter()
        .filter_map(|(k, h)| {
            let i = FIELDS.iter().position(|f| f.0 == k)?;
            Some((
                h.clone(),
                r.rows
                    .iter()
                    .find(|p| !p.gone)
                    .map_or_else(String::new, |p| preview_cell(p, i, r)),
            ))
        })
        .collect()
}

/// S17 for `month`: the saved mapping, or the default before the first save.
#[server]
pub async fn payroll_columns(#[server(default)] month: String) -> Result<Columns, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| store::columns(c, &user, &month).await)
        .await
        .map_err(|e| crate::internal("payroll columns", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Only an HR admin can see payroll."))
}

/// S17's Save: then back to S16, where the Export is one click.
#[server]
pub async fn save_payroll_columns(
    #[server(default)] month: String,
    #[server(default)] columns: Vec<ColumnRow>,
) -> Result<(), ServerFnError> {
    save(&month, ordered(&columns), "/payroll?m=").await
}

/// S17's Reset to default: stays on S17.
#[server]
pub async fn reset_payroll_columns(#[server(default)] month: String) -> Result<(), ServerFnError> {
    save(&month, default_mapping(), "/payroll/columns?reset=1&m=").await
}

#[cfg(feature = "ssr")]
async fn save(month: &str, map: Mapping, to: &str) -> Result<(), ServerFnError> {
    let r = crate::auth::in_session(async |c, user| store::save_mapping(c, &user, &map).await)
        .await
        .map_err(|e| crate::internal("save payroll columns", e))?;
    match r.flatten() {
        Some(Ok(())) => {
            leptos_axum::redirect(&format!("{to}{}", month_param(month)));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new("Only an HR admin can change payroll.")),
    }
}

/// `month` for a URL: only `YYYY-MM` shaped text, else nothing (this month).
#[cfg(feature = "ssr")]
pub fn month_param(month: &str) -> &str {
    let ok = month.len() == 7 && month.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    if ok { month } else { "" }
}

#[cfg(feature = "ssr")]
/// RFC 4180 with a byte-order mark, so Excel reads it as UTF-8 (TRD §7).
pub fn csv(headers: &[String], rows: &[Vec<String>]) -> String {
    let line = |cells: Vec<String>| cells.join(",") + "\r\n";
    let mut out = String::from('\u{feff}');
    out += &line(
        headers
            .iter()
            .map(|h| crate::settings::csv_cell(h))
            .collect(),
    );
    for r in rows {
        out += &line(r.iter().map(|v| crate::settings::csv_cell(v)).collect());
    }
    out
}

/// A Pay period waiting for its Export, as the inbox pins it (#194).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Due {
    /// `YYYY-MM`.
    pub month: String,
    /// The period's last day, in the Company's date format.
    pub ends: String,
    /// Days from today to that day; negative once the period has closed.
    pub days_left: i64,
}

/// What's dated on HR's home: the pinned Pay periods, the next one to be pinned as
/// (`YYYY-MM`, the day it appears), who is leaving as (id, name, last day) (#203), and who is
/// Purged within 30 days (#206), and whose Documents expire within 30 days (#207).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pinned {
    pub due: Vec<Due>,
    pub next: Option<(String, String)>,
    pub leavers: Vec<(String, String, String)>,
    pub deletions: Vec<crate::offboard::Deletion>,
    pub expiring: Vec<crate::Expiring>,
}

/// The inbox's payroll, for HR admins; an error for anyone else.
#[server]
pub async fn payroll_due() -> Result<Pinned, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        let due = store::due(c, &user, None).await?;
        let next = store::next_due(c, &user, None).await?;
        let leavers = crate::offboard::store::leavers(c, &user).await?;
        let deletions = crate::offboard::store::deletions(c, &user).await?;
        let expiring = crate::documents::expiring(c, &user).await?;
        Ok(due.zip(next).zip(leavers).zip(deletions).zip(expiring).map(
            |((((due, next), leavers), deletions), expiring)| Pinned {
                due,
                next,
                leavers,
                deletions,
                expiring,
            },
        ))
    })
    .await
    .map_err(|e| crate::internal("payroll due", e))?;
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

/// What a cell changed from, as the S16 design shows it: the old value struck through and the
/// new one. Pay, bank and ID cells only say they changed.
fn changed(p: &Row, cell: &str) -> impl IntoView + use<> {
    let of: Vec<&Change> = p
        .changes
        .iter()
        .filter(|c| group(&c.field) == cell)
        .collect();
    let hidden = of.iter().any(|c| c.new.is_none());
    let none = |v: &Option<String>| match v.as_deref() {
        Some("") | None => "none".to_owned(),
        Some(v) => v.to_owned(),
    };
    let shown = of
        .into_iter()
        .filter(|c| c.new.is_some())
        .map(|c| {
            let label = FIELDS.iter().find(|f| f.0 == c.field).map_or("", |f| f.1);
            view! {
                <span class="block text-xs md:whitespace-nowrap">
                    {label}": "<s class="text-ink-3" aria-label="was">{none(&c.old)}</s>" → "<span class="font-medium">{none(&c.new)}</span>
                </span>
            }
        })
        .collect_view();
    view! {
        {hidden.then(|| view! { <span class=TAG>"Changed"</span> })}
        {shown}
    }
}

fn table(r: &Readiness, only: bool) -> impl IntoView + use<> {
    let (dates, numbers) = (r.date_format.clone(), r.number_format.clone());
    let rows = r
        .rows
        .iter()
        .filter(|p| !only || moved(p))
        .map(|p| {
            let mark = |cell: &str| {
                if p.changes.iter().any(|c| group(&c.field) == cell) { CHANGED } else { "" }
            };
            let unpaid = p.unpaid_days > 0.0;
            let tags = [
                (!p.pay_changes.is_empty()).then_some("Pay change"),
                p.starter.is_some().then_some("Starter"),
                p.leaver.is_some().then_some("Leaver"),
                unpaid.then_some("Unpaid leave"),
                p.is_new.then_some("New since the Export"),
            ]
            .into_iter()
            .flatten()
            .map(str::to_owned)
            .chain(p.back_dated.first().map(|d| format!("Back-dated to {}", format::date(d, &dates))))
            .map(|t| view! { <span class=TAG>{t}</span> })
            .collect_view();
            let changes = p
                .pay_changes
                .iter()
                .map(|d| format!("New rate from {}", format::date(d, &dates)))
                .chain(p.back_dated.iter().map(|d| format!("Back-dated rate from {}", format::date(d, &dates))))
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
            let pay_class = match (&p.pay, p.pay_changes.is_empty() && p.back_dated.is_empty()) {
                (None, _) => MISSING,
                (_, false) => CHANGED,
                _ => "",
            };
            let status = match (&p.starter, &p.leaver) {
                _ if p.gone => "Left".to_owned(),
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
                        {changed(p, "Person")}
                        <span class="flex flex-wrap gap-1">{tags}</span>
                    </th>
                    <td class=format!("{TD}{pay_class}{}", mark("Pay")) role="cell">
                        <span class=CELL_LABEL>"Pay "</span>{pay}{changes}{changed(p, "Pay")}
                    </td>
                    <td class=format!("{TD}{}{}", if p.bank.is_none() { MISSING } else { "" }, mark("Bank account")) role="cell">
                        <span class=CELL_LABEL>"Bank account "</span>
                        {bank}{changed(p, "Bank account")}
                    </td>
                    <td class=format!("{TD}{moved}{}", mark("Status")) role="cell">
                        <span class=CELL_LABEL>"Status "</span><span class="md:whitespace-nowrap">{status}</span>{changed(p, "Status")}
                    </td>
                    <td class=format!("{TD}{}{}", if unpaid { CHANGED } else { "" }, mark("Unpaid days")) role="cell">
                        <span class=CELL_LABEL>"Unpaid days "</span>{days(p.unpaid_days, &numbers)}{changed(p, "Unpaid days")}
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

/// A row "Changed" shows: new, different from the last Export, or with an adjustment.
fn moved(p: &Row) -> bool {
    p.is_new || !p.changes.is_empty() || !p.back_dated.is_empty()
}

/// What S16 shows of the comparison with the last Export: whether only changed rows show, the
/// card of changes, and the Changed / All switch. Nothing when there is no Export to compare with.
fn compare(r: &Readiness, m: &str, show: &str) -> (bool, Option<AnyView>, Option<AnyView>) {
    let Some(b) = &r.base else {
        return (false, None, None);
    };
    let cells = |p: &Row| usize::from(p.is_new) + groups(&p.changes).len();
    let n: usize = r.rows.iter().map(cells).sum();
    let shown = r.rows.iter().filter(|p| moved(p)).count();
    let only = match show {
        "all" => false,
        "changed" => true,
        _ => n > 0,
    };
    let when = if b.same_period {
        format!("the Export on {}", format::date(&b.on, &r.date_format))
    } else {
        month_title(&b.month)
    };
    let heading = format!(
        "{n} {} since {when}",
        if n == 1 { "change" } else { "changes" }
    );
    let tally = |g: &str| {
        r.rows
            .iter()
            .filter(|p| groups(&p.changes).contains(&g))
            .count()
    };
    let kinds = [
        ("New people", r.rows.iter().filter(|p| p.is_new).count()),
        ("Name or job title", tally("Person")),
        ("Pay", tally("Pay")),
        ("Bank and ID", tally("Bank account")),
        ("Start or leave date", tally("Status")),
        ("Unpaid days", tally("Unpaid days")),
    ]
    .into_iter()
    .filter(|k| k.1 > 0)
    .map(|(name, n)| view! { <dt class="text-ink-2">{name}</dt><dd class="font-semibold text-ink">{n}</dd> })
    .collect_view();
    let card = view! {
        <section class=CARD aria-labelledby="since-h">
            <h3 id="since-h" class="text-sm font-medium text-ink-3">{heading}</h3>
            {(n == 0).then(|| view! { <p class="text-sm font-medium text-ink">{format!("Nothing changed since {when}")}</p> })}
            <dl class="grid grid-cols-[1fr_auto] gap-1 text-sm">{kinds}</dl>
        </section>
    }
    .into_any();
    let link = |label: String, view: &str, on: bool| {
        view! {
            <a class=if on { "btn pri max-md:min-h-11" } else { "btn max-md:min-h-11" }
                href=format!("/payroll?m={m}&view={view}") aria-current=on.then_some("true")>{label}</a>
        }
    };
    let toggle = view! {
        <div class="flex flex-wrap gap-2" role="group" aria-label="Rows">
            {link(format!("Changed · {shown}"), "changed", only)}
            {link(format!("All · {}", r.rows.len()), "all", !only)}
        </div>
    }
    .into_any();
    (only, Some(card), Some(toggle))
}

fn period(r: Readiness, confirm: bool, show: &str) -> impl IntoView + use<> {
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
    let export = match (r.mapped, flags.is_empty(), confirm) {
        // no download link: it would save S17's page as the file
        (false, ..) => {
            view! { <a class="btn" href=format!("/payroll/columns?m={m}")>"Export CSV"</a> }.into_any()
        }
        (_, true, _) => {
            view! { <a class="btn" href=format!("/payroll.csv?m={m}") download=format!("payroll-{m}.csv")>"Export CSV"</a> }.into_any()
        }
        (_, false, false) => {
            view! { <a class="btn" href=format!("/payroll?m={m}&confirm=1")>"Export CSV"</a> }
                .into_any()
        }
        (_, false, true) => {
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
    let columns = format!("/payroll/columns?m={m}");
    let tally = |f: fn(&Row) -> bool| r.rows.iter().filter(|p| f(p)).count();
    let counts = [
        ("Pay changes", tally(|p| !p.pay_changes.is_empty())),
        ("Starters", tally(|p| p.starter.is_some())),
        ("Leavers", tally(|p| p.leaver.is_some())),
        ("Unpaid leave", tally(|p| p.unpaid_days > 0.0)),
        (
            "Back-dated adjustments",
            r.rows.iter().map(|p| p.back_dated.len()).sum(),
        ),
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
    let (only, since, toggle) = compare(&r, &m, show);
    view! {
        {header}
        <div class="flex flex-wrap items-start gap-2">
            {export}
            <a class="btn" href=columns>"Column mapping"</a>
            <a class="btn" href="/payroll/exports">"Export history"</a>
        </div>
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
            {since}
        </div>
        <p class="text-sm text-ink-2">{format!("Rows: {}. Pay and bank values are masked.", r.rows.len())}</p>
        {toggle}
        {table(&r, only)}
    }
    .into_any()
}

/// S16 at `/payroll`: `?m=YYYY-MM` picks the Pay period.
#[component]
pub fn Payroll() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let q = use_query_map();
    let confirm = move || q.read().get("confirm").is_some();
    let show = move || q.read().get("view").unwrap_or_default();
    let data = Resource::new(
        move || q.read().get("m").unwrap_or_default(),
        payroll_readiness,
    );
    view! {
        <Title text="Payroll — HRMS"/>
        <Transition fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match data.await {
                    Ok(r) => period(r, confirm(), &show()).into_any(),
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

/// S17 at `/payroll/columns`: which fields the Export holds, under which names, in which order.
#[component]
pub fn PayrollColumns() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let q = use_query_map();
    let save = ServerAction::<SavePayrollColumns>::new();
    let reset = ServerAction::<ResetPayrollColumns>::new();
    // `reset` is in the key, so the page after a reset loads the default, not what it held
    let data = Resource::new(
        move || (q.read().get("m").unwrap_or_default(), q.read().get("reset")),
        |(m, _)| payroll_columns(m),
    );
    let alert =
        Signal::derive(move || failure(save.value().get()).or(failure(reset.value().get())));
    view! {
        <Title text="Column mapping — HRMS"/>
        <Transition fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match data.await {
                    Ok(c) => {
                        let (saved, cancel) = (c.saved, format!("/payroll?m={}", c.month));
                        let (month_a, month_b) = (c.month.clone(), c.month.clone());
                        let rows = c.rows.into_iter().enumerate().map(|(i, r)| {
                            let f = move |k: &str| format!("columns[{i}][{k}]");
                            let label = FIELDS.iter().find(|x| x.0 == r.source).map_or("", |x| x.1);
                            view! {
                                <li class="grid gap-2 border-t border-line-2 px-4 py-3 first:border-t-0 md:grid-cols-[14rem_1fr_6rem] md:items-center md:gap-4">
                                    <input type="hidden" name=f("source") value=r.source.clone()/>
                                    <label class="flex items-center gap-3 text-sm font-medium text-ink max-md:min-h-11">
                                        <input type="checkbox" name=f("include") checked=r.include.is_some() class="size-4 accent-action"/>
                                        {label}
                                    </label>
                                    <label class="grid">
                                        <span class="sr-only">{format!("{label} column name")}</span>
                                        <input class=INPUT name=f("header") value=r.header maxlength="80"/>
                                    </label>
                                    <label class="grid">
                                        <span class="sr-only">{format!("{label} position")}</span>
                                        <input class=INPUT name=f("position") type="number" min="1" value=r.position/>
                                    </label>
                                </li>
                            }
                        }).collect_view();
                        let sample = c.preview.iter().any(|p| !p.1.is_empty());
                        let preview = c.preview.into_iter().map(|(h, v)| view! {
                            <dt class="text-ink-3">{h}</dt><dd class="break-words font-medium text-ink">{v}</dd>
                        }).collect_view();
                        let lead = if saved {
                            "Your accountant gets these columns, in this order."
                        } else {
                            "The first Export asks which columns your accountant expects. You can change this later."
                        };
                        view! {
                            <h1 class="text-xl font-semibold text-ink">"Column mapping"</h1>
                            <p class="text-sm text-ink-2">{lead}</p>
                            {move || q.read().get("reset").is_some().then(|| view! {
                                <p role="status" class="text-sm font-medium text-ink">"Back to the default columns."</p>
                            })}
                            <ActionForm action=save attr:class=CARD>
                                <input type="hidden" name="month" value=month_a/>
                                <Alert message=alert/>
                                <ul class="rounded-lg border border-line" aria-label="Columns">{rows}</ul>
                                <div class="flex flex-wrap gap-2">
                                    <button type="submit" class="btn pri max-md:min-h-11" disabled=move || save.pending().get()>"Save mapping"</button>
                                    <a class="btn max-md:min-h-11" href=cancel>"Cancel"</a>
                                </div>
                            </ActionForm>
                            <ActionForm action=reset attr:class="grid justify-items-start">
                                <input type="hidden" name="month" value=month_b/>
                                <button type="submit" class="btn max-md:min-h-11" disabled=move || reset.pending().get()>"Reset to default"</button>
                            </ActionForm>
                            <section class=CARD aria-labelledby="preview-h">
                                <h2 id="preview-h" class="text-sm font-medium text-ink-3">"What the accountant receives"</h2>
                                {(!sample).then(|| view! { <p class="text-sm text-ink-2">"No one works here this month, so there is no sample row."</p> })}
                                <dl class="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-x-4 gap-y-1 text-sm">{preview}</dl>
                                <p class="text-sm text-ink-2">"The first row. Pay, bank and ID values are masked here and full in the file."</p>
                            </section>
                        }.into_any()
                    }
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
    use super::{
        Columns, Due, FIELDS, Mapping, Readiness, Row, csv, default_mapping, flags, form_rows,
        preview,
    };
    use crate::authorize::{Action, Target, actor, authorize};
    use crate::employees::{mask, per};
    use crate::export_history as history;
    use crate::leave::count;
    use sqlx::PgConnection;

    /// The 16 export cells of one Employee, in `FIELDS` order, and their id.
    struct FullRow([Option<String>; 16], String);

    impl<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow> for FullRow {
        fn from_row(r: &'r sqlx::postgres::PgRow) -> sqlx::Result<Self> {
            use sqlx::Row;
            let mut cells: [Option<String>; 16] = Default::default();
            for (i, c) in cells.iter_mut().enumerate() {
                *c = r.try_get(i)?;
            }
            Ok(Self(cells, r.try_get(16)?))
        }
    }

    /// A Back-dated adjustment the Export of a Pay period carries: a pay change dated before it,
    /// in a period that had been exported when it was entered, and not carried by another period's.
    #[derive(sqlx::FromRow)]
    struct Adjustment {
        employee: String,
        name: String,
        job_title: Option<String>,
        frequency: String,
        was: String,
        now: String,
        on_date: String,
        rate: String,
    }

    async fn adjustments(c: &mut PgConnection, first: &str) -> sqlx::Result<Vec<Adjustment>> {
        sqlx::query_as(
            "select e.id::text as employee, e.first_name || ' ' || e.last_name as name, e.job_title,
                    h.frequency::text as frequency, h.was::text as was, h.amount::text as now,
                    h.effective_date::text as on_date, h.id::text as rate
             from (select id, employee_id, amount, frequency, effective_date, created_at,
                          lag(amount) over w as was, lag(frequency) over w as was_f
                   from pay_rate
                   window w as (partition by employee_id order by effective_date)) h
             join employee e on e.id = h.employee_id
             where h.effective_date < $1::date and h.was is not null
               and (h.was, h.was_f) is distinct from (h.amount, h.frequency)
               and exists (select from payroll_export x
                           where h.effective_date between x.period_start and x.period_end
                             and x.exported_at < h.created_at)
               and not exists (select from payroll_export x
                               where x.period_start <> $1::date and h.id = any (x.adjustments))
             order by e.first_name, e.last_name, h.effective_date",
        )
        .bind(first)
        .fetch_all(c)
        .await
    }

    /// Cell `i` of `FIELDS` as the file holds it.
    fn cell(i: usize, v: String, dates: &str, numbers: &str) -> String {
        match i {
            2 | 4 | 5 | 9 if !v.is_empty() => crate::format::number(&v, numbers),
            6..=8 if !v.is_empty() => crate::format::date(&v, dates),
            _ => v,
        }
    }

    /// An adjustment's line: the person and the pay change. "Pay" stays empty, so the line can't
    /// be read as a second salary.
    fn line(a: &Adjustment, dates: &str, numbers: &str) -> Vec<String> {
        let mut cells = vec![String::new(); FIELDS.len()];
        for (i, v) in [
            (0, &a.name),
            (3, &a.frequency),
            (4, &a.was),
            (5, &a.now),
            (6, &a.on_date),
        ] {
            cells[i] = cell(i, v.clone(), dates, numbers);
        }
        cells[1] = a.job_title.clone().unwrap_or_default();
        cells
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
        bool,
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
        let (today, date_format, number_format, mapped): (String, String, String, bool) =
            sqlx::query_as(
                "select (now() at time zone time_zone)::date::text, date_format, number_format,
                    exists (select 1 from column_mapping)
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
        let due = adjustments(c, &first).await?;
        let owed: Vec<&str> = due.iter().map(|a| a.employee.as_str()).collect();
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
                    case when e.end_date between p.first and p.last then e.end_date::text end,
                    (select coalesce(sum(m.unpaid_days), 0)::float8
                     from leave_request r join leave_request_month m on m.request_id = r.id
                     where r.employee_id = e.id and r.status = 'approved' and m.month = p.first),
                    array(select r.id::text from leave_request r
                          where r.employee_id = e.id and r.status = 'pending'
                            and r.start_date <= p.last and r.end_date >= p.first
                          order by r.start_date),
                    coalesce(e.end_date < p.first, false)
             from employee e
             cross join (select $1::date as first,
                                ($1::date + interval '1 month - 1 day')::date as last) p
             left join employee_sensitive s on s.employee_id = e.id
             where (e.start_date <= p.last and (e.end_date is null or e.end_date >= p.first))
                or e.id = any ($2::text[]::uuid[])
             order by e.first_name, e.last_name",
        )
        .bind(&first)
        .bind(&owed)
        .fetch_all(&mut *c)
        .await?;
        let mut rows: Vec<Row> = rows
            .into_iter()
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
                    gone,
                ) = r;
                let back_dated = due
                    .iter()
                    .filter(|a| a.employee == id)
                    .map(|a| a.on_date.clone())
                    .collect();
                Row {
                    back_dated,
                    gone,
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
                    changes: Vec::new(),
                    is_new: false,
                }
            })
            .collect();
        let base = match history::baseline(c, &first).await? {
            Some((base, saved)) => {
                let now = full_rows(c, &first, &date_format, &number_format).await?;
                for (id, d) in history::diff(&saved, &now) {
                    let Some(row) = rows.iter_mut().find(|r| r.id == id) else {
                        continue;
                    };
                    match d {
                        Some(changes) => row.changes = changes,
                        None => row.is_new = true,
                    }
                }
                Some(base)
            }
            None => None,
        };
        Ok(Some(Readiness {
            month: first,
            date_format,
            number_format,
            mapped,
            base,
            rows,
        }))
    }

    /// The Pay periods to export at the instant `at` (else now): this one from 5 days before its
    /// last day, and the one before, until exported. A Company founded after a period's window
    /// opened is never asked for it. None unless `user` may export payroll.
    // shortcut: a period older than last month's is no longer pinned.
    pub async fn due(
        c: &mut PgConnection,
        user: &str,
        at: Option<&str>,
    ) -> sqlx::Result<Option<Vec<Due>>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::PayrollExport, &Target::Company).is_err() {
            return Ok(None);
        }
        let rows: Vec<(String, String, i32, String)> = sqlx::query_as(
            "with t as (
                 select (coalesce($1::timestamptz, now()) at time zone time_zone)::date as today,
                        (created_at at time zone time_zone)::date as founded, date_format
                 from company)
             select to_char(p.first, 'YYYY-MM'), p.last::text, p.last - t.today, t.date_format
             from t,
                  lateral (values (date_trunc('month', t.today)::date),
                                  ((date_trunc('month', t.today) - interval '1 month')::date)) m (first),
                  lateral (select m.first, (m.first + interval '1 month - 1 day')::date as last) p
             where t.today >= p.last - 5 and t.founded < p.last - 5
               and not exists (select from payroll_export x where x.period_start = p.first)
             order by p.first",
        )
        .bind(at)
        .fetch_all(c)
        .await?;
        Ok(Some(
            rows.into_iter()
                .map(|(month, last, days_left, dates)| Due {
                    month,
                    ends: crate::format::date(&last, &dates),
                    days_left: days_left.into(),
                })
                .collect(),
        ))
    }

    /// The next Pay period the inbox will pin, as (`YYYY-MM`, the day it appears, in the
    /// Company's date format). Outer None unless `user` may export payroll.
    pub async fn next_due(
        c: &mut PgConnection,
        user: &str,
        at: Option<&str>,
    ) -> sqlx::Result<Option<Option<(String, String)>>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::PayrollExport, &Target::Company).is_err() {
            return Ok(None);
        }
        let row: Option<(String, String, String)> = sqlx::query_as(
            "with t as (
                 select (coalesce($1::timestamptz, now()) at time zone time_zone)::date as today,
                        date_format
                 from company)
             select to_char(p.first, 'YYYY-MM'), (p.last - 5)::text, t.date_format
             from t,
                  lateral (select (date_trunc('month', t.today) + make_interval(months => n))::date
                                      as first from generate_series(0, 2) n) m,
                  lateral (select m.first, (m.first + interval '1 month - 1 day')::date as last) p
             where p.last - 5 > t.today
               and not exists (select from payroll_export x where x.period_start = p.first)
             order by p.first limit 1",
        )
        .bind(at)
        .fetch_optional(c)
        .await?;
        Ok(Some(row.map(|(month, on, dates)| {
            (month, crate::format::date(&on, &dates))
        })))
    }

    /// Each Employee's 16 export cells for the Pay period starting `first`, formatted as the
    /// file holds them, with their id. In the order of S16's rows.
    pub(crate) async fn full_rows(
        c: &mut PgConnection,
        first: &str,
        dates: &str,
        numbers: &str,
    ) -> sqlx::Result<Vec<(String, Vec<String>)>> {
        let rows = sqlx::query_as::<_, FullRow>(
            "select e.first_name || ' ' || e.last_name, e.job_title,
                    cur.amount, cur.frequency, chg.was, chg.now, chg.on_date,
                    case when e.start_date >= p.first then e.start_date::text end,
                    case when e.end_date <= p.last then e.end_date::text end,
                    (select coalesce(sum(m.unpaid_days), 0)::text
                     from leave_request r join leave_request_month m on m.request_id = r.id
                     where r.employee_id = e.id and r.status = 'approved' and m.month = p.first),
                    s.bank_account_name, s.bank_name, s.bank_account_number, s.bank_routing_code,
                    s.national_id, s.tax_id, e.id::text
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
        .bind(first)
        .fetch_all(c)
        .await?;
        Ok(rows
            .into_iter()
            .map(|FullRow(row, id)| {
                let cells = row
                    .into_iter()
                    .enumerate()
                    .map(|(i, v)| cell(i, v.unwrap_or_default(), dates, numbers))
                    .collect();
                (id, cells)
            })
            .collect())
    }

    /// The Company's saved Column mapping; None before the first save.
    pub async fn mapping(c: &mut PgConnection) -> sqlx::Result<Option<Mapping>> {
        let m: Mapping = sqlx::query_as(
            "select e.v ->> 'source', e.v ->> 'header'
             from column_mapping m, jsonb_array_elements(m.columns) with ordinality e (v, n)
             order by e.n",
        )
        .fetch_all(c)
        .await?;
        Ok((!m.is_empty()).then_some(m))
    }

    /// S17 for `month`. None unless `user` may export payroll.
    pub async fn columns(
        c: &mut PgConnection,
        user: &str,
        month: &str,
    ) -> sqlx::Result<Option<Columns>> {
        let Some(r) = readiness(c, user, month).await? else {
            return Ok(None);
        };
        let map = mapping(c).await?.unwrap_or_else(default_mapping);
        Ok(Some(Columns {
            month: r.month[..7].to_owned(),
            saved: r.mapped,
            rows: form_rows(&map),
            preview: preview(&r, &map),
        }))
    }

    /// Saves the Column mapping and records the change. None unless `user` may export payroll;
    /// else what is wrong with `map`, in words for HR.
    pub async fn save_mapping(
        c: &mut PgConnection,
        user: &str,
        map: &[(String, String)],
    ) -> sqlx::Result<Option<Result<(), &'static str>>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::PayrollExport, &Target::Company).is_err() {
            return Ok(None);
        }
        let known = |k: &String| FIELDS.iter().any(|f| f.0 == k);
        if map.is_empty() {
            return Ok(Some(Err("Pick at least one column.")));
        }
        if !map.iter().all(|m| known(&m.0))
            || map
                .iter()
                .enumerate()
                .any(|(i, a)| map[..i].iter().any(|b| b.0 == a.0))
        {
            return Ok(Some(Err("Pick columns from the list, each once.")));
        }
        if map.iter().any(|m| m.1.is_empty()) {
            return Ok(Some(Err("Give every column a name.")));
        }
        if map
            .iter()
            .any(|m| m.1.chars().count() > 80 || m.1.chars().any(char::is_control))
        {
            return Ok(Some(Err(
                "Column names are up to 80 characters, on one line.",
            )));
        }
        let (keys, headers): (Vec<&str>, Vec<&str>) =
            map.iter().map(|m| (m.0.as_str(), m.1.as_str())).unzip();
        let old: Option<String> = sqlx::query_scalar(
            "select string_agg(e.v ->> 'header', ', ' order by e.n)
             from column_mapping m, jsonb_array_elements(m.columns) with ordinality e (v, n)",
        )
        .fetch_one(&mut *c)
        .await?;
        sqlx::query(
            "insert into column_mapping (company_id, columns)
             select u.company_id,
                    (select jsonb_agg(jsonb_build_object('source', t.s, 'header', t.h) order by t.n)
                     from unnest($2::text[], $3::text[]) with ordinality t (s, h, n))
             from app_user u where u.id = $1::uuid
             on conflict (company_id) do update set columns = excluded.columns, updated_at = now()",
        )
        .bind(user)
        .bind(&keys)
        .bind(&headers)
        .execute(&mut *c)
        .await?;
        let new = Some(headers.join(", "));
        crate::settings::record(
            c,
            user,
            "column_mapping",
            None,
            &["columns"],
            &[old],
            &[new],
        )
        .await?;
        Ok(Some(Ok(())))
    }

    pub enum Export {
        /// No Column mapping is saved yet: S17 comes first.
        Mapping,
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
        let Some(map) = mapping(c).await? else {
            return Ok(Some(Export::Mapping));
        };
        let (cols, headers): (Vec<usize>, Vec<String>) = map
            .into_iter()
            .filter_map(|(k, h)| Some((FIELDS.iter().position(|f| f.0 == k)?, h)))
            .unzip();
        let flags = flags(&r.rows);
        if !flags.is_empty() && !confirmed {
            return Ok(Some(Export::Confirm));
        }
        let all = full_rows(c, &r.month, &r.date_format, &r.number_format).await?;
        // shortcut: without a "New pay" column a line says nothing, so none is written and the
        // adjustment waits for a mapping that has one; S16 keeps showing it until then.
        let due = if cols.contains(&5) {
            adjustments(c, &r.month).await?
        } else {
            Vec::new()
        };
        let lines: Vec<(&str, Vec<String>)> = due
            .iter()
            .map(|a| {
                let cells = line(a, &r.date_format, &r.number_format);
                (a.employee.as_str(), cells)
            })
            .collect();
        // lines go after the rows: the comparison takes an Employee's first row
        let table: Vec<Vec<String>> = all
            .iter()
            .map(|(_, row)| row)
            .chain(lines.iter().map(|l| &l.1))
            .map(|row| cols.iter().map(|&i| row[i].clone()).collect())
            .collect();
        let carried: Vec<&str> = due.iter().map(|a| a.rate.as_str()).collect();
        let sources: Vec<&str> = cols.iter().map(|&i| FIELDS[i].0).collect();
        let ids: Vec<&str> = all
            .iter()
            .map(|(id, _)| id.as_str())
            .chain(lines.iter().map(|l| l.0))
            .collect();
        // JSON is built in SQL from flat text arrays, so the app needs no JSON crate
        let saved: String = sqlx::query_scalar(
            "insert into payroll_export (company_id, period_start, period_end, exported_by,
                                         columns, rows, flags_ignored, sources, employee_ids,
                                         adjustments)
             select u.company_id, $2::date, ($2::date + interval '1 month - 1 day')::date, u.id,
                    to_jsonb($3::text[]),
                    (select coalesce(jsonb_agg(to_jsonb(($4::text[])[i * $6 + 1 : i * $6 + $6]) order by i), '[]')
                     from generate_series(0, cardinality($4::text[]) / $6 - 1) i),
                    to_jsonb($5::text[]), $7::text[], $8::text[]::uuid[], $9::text[]::uuid[]
             from app_user u where u.id = $1::uuid
             returning id::text",
        )
        .bind(user)
        .bind(&r.month)
        .bind(&headers)
        .bind(table.concat())
        .bind(flags.iter().map(|f| f.0.clone()).collect::<Vec<_>>())
        .bind(cols.len() as i32)
        .bind(&sources)
        .bind(&ids)
        .bind(&carried)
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
        Ok(Some(Export::File(
            r.month[..7].to_owned(),
            csv(&headers, &table),
        )))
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
            "-1,234.50",
            "-1+1",
            "-",
            "@SUM(A1)",
            "\tx",
            "\rx",
            "Lee, \"Jo\"\nB",
        ]
        .map(row);
        let headers = ["=Name", "Job title"].map(String::from);
        let out = super::csv(&headers, &rows);
        assert!(out.starts_with('\u{feff}'));
        assert!(
            out.lines()
                .next()
                .unwrap()
                .starts_with("\u{feff}\"'=Name\",\"Job title\"")
        );
        for want in [
            "\"'=1+1\"",
            "\"'+1\"",
            "\"-1\"",
            "\"-1,234.50\"",
            "\"'-1+1\"",
            "\"'-\"",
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
