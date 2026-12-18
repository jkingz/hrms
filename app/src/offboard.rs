//! S13 Offboard (#203, TRD §9) at `/people/{id}/offboard`: HR picks the last working day, sees what
//! happens and when, then confirms. Two steps, so the consequences are read before the confirm
//! and it works without JavaScript. Once confirmed, the same page says what is scheduled.

use crate::{Alert, Failed, INPUT, INTERNAL, LABEL, SELECT, Skeleton, failure, hr_page, signed_in};
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Why someone leaves, as HR picks it; stored as shown.
pub const REASONS: [&str; 5] = [
    "Resigned",
    "Contract ended",
    "Dismissed",
    "Retired",
    "Other",
];

/// An Employee about to be Purged, as the inbox says it (#206). Dates are in the Company's format.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deletion {
    pub id: String,
    pub who: String,
    /// Their last day, and their Purge date.
    pub left: String,
    pub on: String,
    /// Days from today to the Purge date.
    pub days_left: i32,
}

/// S13 for one Employee. Dates are in the Company's format unless noted.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Offboarding {
    pub name: String,
    pub first: String,
    /// "Logistics Lead · Logistics · since 2 Feb 2021"
    pub meta: String,
    /// An example date, for the input.
    pub example: String,
    /// Their last day, once they are leaving.
    pub scheduled: Option<String>,
    /// With `scheduled`, that day hasn't passed, so it can be cancelled.
    pub cancellable: bool,
    /// Why they can't be offboarded at all.
    pub blocked: Option<String>,
    /// Why the day asked for can't be their last.
    pub problem: Option<String>,
    /// What happens with the day asked for.
    pub plan: Option<Plan>,
}

/// What offboarding on a chosen day does.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    /// The last day, ISO, to confirm with.
    pub iso: String,
    pub last: String,
    /// The day after, when the record is archived.
    pub next: String,
    /// The Purge date, and the Retention period before it.
    pub purge: String,
    pub kept: String,
    /// Each tracked Balance left on that day, as "7 of 20 Annual days".
    pub left: Vec<String>,
    /// The leave after it that will be cancelled, as "Annual, 22 Dec – 23 Dec".
    pub cancelled: Vec<String>,
    /// Leave that starts by that day and ends after it, as (request id, dates): it blocks.
    pub across: Vec<(String, String)>,
    /// Direct reports to move, as (id, name, job title).
    pub reports: Vec<(String, String, String)>,
    /// Who can take them, as (id, name).
    pub managers: Vec<(String, String)>,
}

/// S13's content, for HR admins; `last` is the last day as typed, "" before one is chosen.
#[server]
pub async fn offboard_plan(
    id: String,
    #[server(default)] last: String,
) -> Result<Offboarding, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| store::view(c, &user, &id, &last).await)
        .await
        .map_err(|e| crate::internal("offboard plan", e))?;
    match r {
        Some(Ok(o)) => Ok(o),
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(crate::NO_ONE)),
    }
}

/// Confirms S13 (`Offboard`), then shows it as scheduled. `managers` is each Direct report's new
/// Manager, as `to-<report id>` (the form parser takes a key starting with a digit for an index)
/// to an id or "none".
#[server]
pub async fn offboard(
    id: String,
    last: String,
    #[server(default)] reason: String,
    #[server(default)] note: String,
    #[server(default)] managers: BTreeMap<String, String>,
) -> Result<(), ServerFnError> {
    let managers = managers
        .into_iter()
        .filter_map(|(k, v)| Some((k.strip_prefix("to-")?.to_owned(), v)))
        .collect();
    let r = crate::auth::in_session(async |c, user| {
        store::offboard(c, &user, &id, &last, &reason, &note, &managers).await
    })
    .await
    .map_err(|e| crate::internal("offboard", e))?;
    match r {
        Some(Ok(())) => {
            leptos_axum::redirect(&format!("/people/{id}/offboard"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(crate::NO_ONE)),
    }
}

/// Cancels a scheduled offboarding (`Offboard`, #204), then shows the profile.
#[server]
pub async fn cancel_offboarding(id: String) -> Result<(), ServerFnError> {
    let r = crate::auth::in_session(async |c, user| store::cancel(c, &user, &id).await)
        .await
        .map_err(|e| crate::internal("cancel offboarding", e))?;
    match r {
        Some(Ok(())) => {
            leptos_axum::redirect(&format!("/people/{id}"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(crate::NO_ONE)),
    }
}

/// One dated step of the timeline.
fn step(when: String, sub: &'static str, title: String, body: impl IntoView) -> impl IntoView {
    view! {
        <li class="grid gap-x-4 md:grid-cols-[120px_minmax(0,1fr)]">
            <div class="max-md:border-l-2 max-md:border-line max-md:pl-6 md:text-right">
                <b class="font-semibold text-ink">{when}</b>
                <span class="block text-xs text-ink-3">{sub}</span>
            </div>
            <div class="relative grid gap-3 border-l-2 border-line pb-7 pl-6">
                <span aria-hidden="true" class="absolute -left-[7px] top-1 size-3 rounded-full border-2 border-action bg-surface"></span>
                <h2 class="font-semibold text-ink">{title}</h2>
                {body}
            </div>
        </li>
    }
}

const BOX: &str = "grid gap-4 rounded-lg border border-line bg-surface p-4";

/// The timeline and the confirm, for a day that can be the last.
fn review(id: String, first: String, p: Plan, action: ServerAction<Offboard>) -> AnyView {
    if !p.across.is_empty() {
        return view! {
            <div role="alert" class="rounded-md border border-danger-line bg-danger-tint px-4 py-3 text-sm font-medium text-danger">
                {format!("{first} has leave that starts by {} and ends after it. Change its dates first, or choose another last day.", p.last)}
                <ul class="mt-2 grid gap-1">
                    {p.across.into_iter().map(|(rid, dates)| view! {
                        <li><a class="underline" href=format!("/leave/requests/{rid}")>{dates}</a></li>
                    }).collect_view()}
                </ul>
            </div>
        }
        .into_any();
    }
    let error = Signal::derive(move || failure(action.value().get()));
    let moving = p.reports.len();
    let reports = (moving > 0).then(|| view! {
        <fieldset class="grid gap-2">
            <legend class="mb-1 text-sm font-medium text-ink-2">{format!("{first}'s direct reports go to")}</legend>
            {p.reports.into_iter().map(|(rid, name, title)| {
                let options = p.managers.iter().filter(|(m, _)| *m != rid).map(|(m, n)| view! {
                    <option value=m.clone()>{n.clone()}</option>
                }).collect_view();
                view! {
                    <label class="grid items-center gap-x-4 gap-y-1.5 border-t border-line-2 pt-2 sm:grid-cols-[minmax(0,1fr)_220px]">
                        <span class="wrap-anywhere"><span class="sr-only">"New manager for "</span>
                            <span class="font-medium text-ink">{name}</span>
                            <span class="block text-xs text-ink-3">{title}</span></span>
                        <select class=SELECT name=format!("managers[to-{rid}]") required>
                            <option value="">"Choose a manager"</option>
                            {options}
                            <option value="none">"No manager (requests come to HR)"</option>
                        </select>
                    </label>
                }
            }).collect_view()}
        </fieldset>
    });
    let cancelled = p.cancelled.clone();
    let leave = if cancelled.is_empty() {
        view! { <p class="text-sm text-ink-2">"No leave after this day to cancel."</p> }.into_any()
    } else {
        view! {
            <div class="text-sm font-medium text-pending">
                <p>"This leave is after the last day and will be cancelled:"</p>
                <ul class="mt-1 list-disc pl-5">{cancelled.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
            </div>
        }
        .into_any()
    };
    let left = if p.left.is_empty() {
        "There is no leave balance to settle.".to_owned()
    } else {
        format!(
            "{} will be left. Settle them by hand with your payroll provider.",
            p.left.join(" and ")
        )
    };
    let count = p.cancelled.len();
    view! {
        <ActionForm action attr:class="grid gap-2">
            <input type="hidden" name="id" value=id.clone()/>
            <input type="hidden" name="last" value=p.iso/>
            <ol>
                {step("Today".into(), "", "You schedule it".into(), view! {
                    <div class=BOX.to_owned() + " sm:grid-cols-2">
                        <label class=LABEL>"Reason"
                            <select class=SELECT name="reason" required aria-describedby="reason-hint">
                                <option value="">"Choose a reason"</option>
                                {REASONS.map(|r| view! { <option value=r>{r}</option> }).collect_view()}
                            </select>
                            <span id="reason-hint" class="text-xs font-regular text-ink-3">"In the app, only HR sees this. It is part of their own data download"</span>
                        </label>
                        <label class=LABEL>
                            <span>"Note"<span class="font-regular text-ink-3">" optional"</span></span>
                            <input class=INPUT type="text" name="note" maxlength="500" autocomplete="off"/>
                        </label>
                    </div>
                    {reports.map(|r| view! { <div class=BOX>{r}</div> })}
                })}
                {step(p.last.clone(), "Last working day", format!("{first}'s last day"), view! {
                    <p class="text-ink-2">{format!("Their login stops at the end of the day. From {} the record is read-only.", p.next)}</p>
                    {leave}
                })}
                {step("Payroll".into(), "That month's export", "Payroll gets the last day".into(), view! {
                    <p class="text-ink-2">{left}</p>
                })}
                {step(p.purge, "", "The record is deleted".into(), view! {
                    <p class="text-ink-2">{format!("{} after the last day, your retention period.", p.kept)}</p>
                })}
            </ol>
            <section class=BOX aria-labelledby="confirm-h">
                <h2 id="confirm-h" class="text-lg font-semibold text-ink">{format!("Offboard {first} on {}?", p.last)}</h2>
                <ul class="list-disc pl-5 text-ink-2">
                    <li>{format!("Their login stops at the end of {}", p.last)}</li>
                    {(moving > 0).then(|| view! {
                        <li>{format!("{moving} direct report{} to a new manager today", if moving == 1 { " moves" } else { "s move" })}</li>
                    })}
                    {(count > 0).then(|| view! {
                        <li>{format!("{count} leave request{} cancelled, and the people involved are told", if count == 1 { " is" } else { "s are" })}</li>
                    })}
                </ul>
                <Alert message=error/>
                <div class="flex flex-wrap justify-end gap-2">
                    <a class="btn" href=format!("/people/{id}")>"Go back"</a>
                    <button type="submit" class="btn danger" disabled=move || action.pending().get()
                        aria-busy=move || action.pending().get().to_string()>
                        {let label = format!("Offboard {first}"); move || if action.pending().get() { "Saving".to_owned() } else { label.clone() }}
                    </button>
                </div>
            </section>
        </ActionForm>
    }
    .into_any()
}

/// Cancelling, under the last day; it says what cancelling won't put back.
fn cancelling(id: String, first: &str, cancel: ServerAction<CancelOffboarding>) -> AnyView {
    let error = Signal::derive(move || failure(cancel.value().get()));
    view! {
        <section class="rounded-lg border border-line bg-surface p-6" aria-labelledby="cancel-h">
            <h2 id="cancel-h" class="text-lg font-semibold text-ink">{format!("Is {first} staying?")}</h2>
            <p class="mt-1 text-ink-2">{format!("Cancelling clears {first}'s last day and the reason. Leave cancelled by the offboarding won't be restored, and direct reports stay with their new manager.")}</p>
            <Alert message=error/>
            <ActionForm action=cancel attr:class="mt-4">
                <input type="hidden" name="id" value=id/>
                <button type="submit" class="btn" disabled=move || cancel.pending().get()
                    aria-busy=move || cancel.pending().get().to_string()>
                    {move || if cancel.pending().get() { "Cancelling" } else { "Cancel offboarding" }}
                </button>
            </ActionForm>
        </section>
    }
    .into_any()
}

fn page(
    id: String,
    typed: String,
    o: Offboarding,
    action: ServerAction<Offboard>,
    cancel: ServerAction<CancelOffboarding>,
) -> AnyView {
    let first = o.first;
    let initials: String = o
        .name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect();
    let back = format!("/people/{id}");
    let body = if let Some(day) = o.scheduled {
        let below = if o.cancellable {
            cancelling(id, &first, cancel)
        } else {
            view! { <p class="text-sm text-ink-2">"That day has passed, so the offboarding can't be cancelled."</p> }
                .into_any()
        };
        view! {
            <section class="rounded-lg border border-line bg-surface p-6" role="status">
                <h2 class="text-lg font-semibold text-ink">{format!("{first}'s last day is {day}")}</h2>
                <p class="mt-1 text-ink-2">"Their login stops at the end of that day, and the record is read-only from then."</p>
                <a class="btn mt-4" href=back>{format!("Back to {first}'s profile")}</a>
            </section>
            {below}
        }
        .into_any()
    } else if let Some(why) = o.blocked {
        view! {
            <Alert message=Signal::derive(move || Some(why.clone()))/>
            <a class="btn justify-self-start" href=back>{format!("Back to {first}'s profile")}</a>
        }
        .into_any()
    } else {
        let bad = o.problem.is_some();
        view! {
            <form method="get" action=format!("/people/{id}/offboard") class=BOX.to_owned() + " mb-4">
                <label class=LABEL>"Last working day"
                    <input class=INPUT.to_owned() + " sm:max-w-60 aria-invalid:border-danger" type="text" name="last" required autocomplete="off"
                        value=typed placeholder=format!("e.g. {}", o.example)
                        aria-invalid=bad.then_some("true") aria-describedby="last-note"/>
                    {match o.problem {
                        Some(p) => view! { <span id="last-note" role="alert" class="text-xs font-medium text-danger">{p}</span> }.into_any(),
                        None => view! { <span id="last-note" class="text-xs font-regular text-ink-3">"Nothing changes until you confirm"</span> }.into_any(),
                    }}
                </label>
                <button type="submit" class="btn justify-self-start">"See what happens"</button>
            </form>
            {o.plan.map(|p| review(id, first, p, action))}
        }
        .into_any()
    };
    view! {
        <Title text=format!("Offboard {} — HRMS", o.name)/>
        <div class="mx-auto grid w-full max-w-[860px] gap-2">
            <div class="mb-4 flex items-center gap-3">
                <span class="av" aria-hidden="true">{initials}</span>
                <div>
                    <h1 class="text-xl font-semibold text-ink">{format!("Offboard {}", o.name)}</h1>
                    <p class="text-sm text-ink-2">{o.meta}</p>
                </div>
            </div>
            {body}
        </div>
    }
    .into_any()
}

/// S13: `?last=` is the last day as typed.
#[component]
pub fn OffboardPage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let (params, q) = (use_params_map(), use_query_map());
    let asked = move || {
        (
            params.read().get("id").unwrap_or_default(),
            q.read().get("last").unwrap_or_default(),
        )
    };
    let data = Resource::new(asked, |(id, last)| offboard_plan(id, last));
    let action = ServerAction::<Offboard>::new();
    let cancel = ServerAction::<CancelOffboarding>::new();
    view! {
        <Suspense fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match data.await {
                    Ok(o) => {
                        let (id, typed) = untrack(asked);
                        page(id, typed, o, action, cancel)
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| data.refetch() page=true/> }.into_any()
                    }
                };
                hr_page(me.await, page)
            })}
        </Suspense>
    }
}

#[cfg(feature = "ssr")]
pub mod store {
    use super::{Deletion, Offboarding, Plan, REASONS};
    use crate::authorize::{Action, Target, actor, authorize};
    use crate::employees::history;
    use crate::format::{date, parse_date};
    use crate::leave::{count::day_number, days, range, store::balances};
    use sqlx::PgConnection;
    use std::collections::BTreeMap;

    const SOLE_HR: &str = "This is your only HR admin, so they can't be offboarded: no one else could manage your company.";
    const ALREADY: &str = "They are leaving already. Reload to see their last day.";

    #[derive(sqlx::FromRow)]
    struct Employee {
        name: String,
        first: String,
        title: String,
        department: Option<String>,
        start: String,
        end: Option<String>,
        today: String,
        date_format: String,
        number_format: String,
        sole_hr: bool,
    }

    async fn employee(c: &mut PgConnection, id: &str) -> sqlx::Result<Employee> {
        sqlx::query_as(
            // an HR admin who is leaving too can't be the one who stays
            "select e.first_name || ' ' || e.last_name as name, e.first_name as first,
                    coalesce(e.job_title, '') as title, d.name as department,
                    e.start_date::text as start, e.end_date::text as \"end\",
                    (now() at time zone co.time_zone)::date::text as today, co.date_format, co.number_format,
                    exists (select from app_user u where u.employee_id = e.id and u.role = 'hr_admin' and u.disabled_at is null)
                    and not exists (select from app_user u join employee o on o.id = u.employee_id
                                    where u.role = 'hr_admin' and u.disabled_at is null
                                      and o.id <> e.id and o.company_id = e.company_id and o.end_date is null) as sole_hr
             from employee e join company co on co.id = e.company_id
             left join department d on d.id = e.department_id
             where e.id::text = $1",
        )
        .bind(id)
        .fetch_one(c)
        .await
    }

    /// Why ISO day `last` can't be their last, if it can't.
    // shortcut: a day already past is refused, since leave taken after it would need undoing; allow it when HR has to record a leaver late
    fn day_problem(e: &Employee, last: &str) -> Option<String> {
        if day_number(last).is_none() || last < e.today.as_str() {
            Some("Choose today or a later day".to_owned())
        } else if last < e.start.as_str() {
            Some(format!(
                "Choose a day on or after their start date, {}",
                date(&e.start, &e.date_format)
            ))
        } else {
            None
        }
    }

    /// Pending or approved leave that ends after `last`, as (id, Leave type, start, end).
    async fn leave_after(
        c: &mut PgConnection,
        id: &str,
        last: &str,
    ) -> sqlx::Result<Vec<(String, String, String, String)>> {
        sqlx::query_as(
            "select r.id::text, t.name, r.start_date::text, r.end_date::text
             from leave_request r join leave_type t on t.id = r.leave_type_id
             where r.employee_id = $1::uuid and r.status in ('pending', 'approved') and r.end_date > $2::date
             order by r.start_date for update of r",
        )
        .bind(id)
        .bind(last)
        .fetch_all(c)
        .await
    }

    async fn reports(
        c: &mut PgConnection,
        id: &str,
    ) -> sqlx::Result<Vec<(String, String, String)>> {
        sqlx::query_as(
            "select id::text, first_name || ' ' || last_name, coalesce(job_title, '') from employee
             where manager_id = $1::uuid and delete_after is null order by first_name, last_name",
        )
        .bind(id)
        .fetch_all(c)
        .await
    }

    /// Everyone who could take their Direct reports: current, staying, not them.
    async fn managers(c: &mut PgConnection, id: &str) -> sqlx::Result<Vec<(String, String)>> {
        sqlx::query_as(
            "select id::text, first_name || ' ' || last_name from employee
             where delete_after is null and end_date is null and id <> $1::uuid order by first_name, last_name",
        )
        .bind(id)
        .fetch_all(c)
        .await
    }

    /// Tracked Balances of `last`'s Leave year, once approved leave after it is cancelled.
    async fn left(
        c: &mut PgConnection,
        id: &str,
        last: &str,
        number_format: &str,
    ) -> sqlx::Result<Vec<String>> {
        let year: i32 = last[..4].parse().unwrap_or_default();
        let back: Vec<(String, f64)> = sqlx::query_as(
            "select r.leave_type_id::text, sum(m.days - m.unpaid_days)::float8
             from leave_request r join leave_request_month m on m.request_id = r.id
             where r.employee_id = $1::uuid and r.status = 'approved' and r.start_date > $2::date
               and extract(year from m.month) = $3
             group by 1",
        )
        .bind(id)
        .bind(last)
        .bind(year)
        .fetch_all(&mut *c)
        .await?;
        Ok(balances(c, id, year.into())
            .await?
            .into_iter()
            .filter_map(|b| {
                let left = b.left()?;
                let returned = back
                    .iter()
                    .find(|(t, _)| *t == b.type_id)
                    .map_or(0.0, |x| x.1);
                let all = b.allowance? + b.carried_over + b.adjustment;
                Some(format!(
                    "{} of {} {} days",
                    days(left + returned, number_format),
                    days(all, number_format),
                    b.name
                ))
            })
            .collect())
    }

    /// S13 for Employee `id` with the last day as `typed`. Ok(Err) is why there is nothing to show.
    pub async fn view(
        c: &mut PgConnection,
        user: &str,
        id: &str,
        typed: &str,
    ) -> sqlx::Result<Result<Offboarding, String>> {
        if let Err(m) = crate::may(c, user, id, Action::Offboard).await? {
            return Ok(Err(m));
        }
        let e = employee(c, id).await?;
        let f = e.date_format.as_str();
        let since = format!("since {}", date(&e.start, f));
        let meta = [Some(e.title.clone()), e.department.clone(), Some(since)]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let mut out = Offboarding {
            name: e.name.clone(),
            first: e.first.clone(),
            meta,
            example: date(&e.today, f),
            scheduled: e.end.as_deref().map(|d| date(d, f)),
            cancellable: e.end.as_ref().is_some_and(|d| *d >= e.today),
            blocked: e.sole_hr.then(|| SOLE_HR.to_owned()),
            problem: None,
            plan: None,
        };
        if typed.trim().is_empty() || out.scheduled.is_some() || out.blocked.is_some() {
            return Ok(Ok(out));
        }
        let Some(last) = parse_date(typed, f) else {
            out.problem = Some(format!("Enter a date like {}", out.example));
            return Ok(Ok(out));
        };
        out.problem = day_problem(&e, &last);
        if out.problem.is_some() {
            return Ok(Ok(out));
        }
        let (next, purge, months): (String, String, i32) = sqlx::query_as(
            "select ($1::date + 1)::text, ($1::date + make_interval(months => retention_months))::date::text,
                    retention_months from company",
        )
        .bind(&last)
        .fetch_one(&mut *c)
        .await?;
        let (across, after): (Vec<_>, Vec<_>) = leave_after(c, id, &last)
            .await?
            .into_iter()
            .partition(|(_, _, start, _)| *start <= last);
        let said = |kind: &str, s: &str, e: &str| format!("{kind}, {}", range(s, e, f));
        out.plan = Some(Plan {
            last: date(&last, f),
            next: date(&next, f),
            purge: date(&purge, f),
            kept: match (months % 12, months / 12) {
                (0, 1) => "1 year".to_owned(),
                (0, y) => format!("{y} years"),
                _ => format!("{months} months"),
            },
            left: left(c, id, &last, &e.number_format).await?,
            cancelled: after.iter().map(|(_, k, s, e)| said(k, s, e)).collect(),
            across: across
                .into_iter()
                .map(|(rid, k, s, e)| (rid, said(&k, &s, &e)))
                .collect(),
            reports: reports(c, id).await?,
            managers: managers(c, id).await?,
            iso: last,
        });
        Ok(Ok(out))
    }

    /// HR offboards Employee `id` on ISO day `last` (`Offboard`): moves their Direct reports as
    /// `new_managers` says (id, or "none"), calls off their leave after that day, and sets the end date and
    /// reason, with Field history, in the caller's transaction. Ok(Err) writes nothing.
    // shortcut: an import can still name someone leaving as a manager; check it there if it happens
    pub async fn offboard(
        c: &mut PgConnection,
        user: &str,
        id: &str,
        last: &str,
        reason: &str,
        note: &str,
        new_managers: &BTreeMap<String, String>,
    ) -> sqlx::Result<Result<(), String>> {
        if let Err(m) = crate::may(c, user, id, Action::Offboard).await? {
            return Ok(Err(m));
        }
        // one at a time per Company, so two HR admins can't each leave the other as the last one
        sqlx::query("select from company for update")
            .execute(&mut *c)
            .await?;
        let e = employee(c, id).await?;
        if e.end.is_some() {
            return Ok(Err(ALREADY.to_owned()));
        }
        if e.sole_hr {
            return Ok(Err(SOLE_HR.to_owned()));
        }
        if let Some(p) = day_problem(&e, last) {
            return Ok(Err(p));
        }
        if !REASONS.contains(&reason) {
            return Ok(Err("Choose a reason.".to_owned()));
        }
        let note = note.trim();
        if note.chars().count() > 500 {
            return Ok(Err("Keep the note to 500 characters.".to_owned()));
        }
        let leave = leave_after(c, id, last).await?;
        if let Some((_, _, s, end, ..)) = leave.iter().find(|l| l.2.as_str() <= last) {
            return Ok(Err(format!(
                "{} has leave on {}, across the last day. Change its dates first.",
                e.first,
                range(s, end, &e.date_format)
            )));
        }
        let staying = managers(c, id).await?;
        let (mut moves, mut unassigned) = (Vec::new(), Vec::new());
        for (rid, name, _) in reports(c, id).await? {
            match new_managers.get(&rid).map(String::as_str) {
                Some("none") => moves.push((rid, None)),
                Some(m) if m != rid && staying.iter().any(|(s, _)| s == m) => {
                    moves.push((rid, Some(m.to_owned())));
                }
                _ => unassigned.push(name),
            }
        }
        if !unassigned.is_empty() {
            return Ok(Err(format!(
                "Choose a new manager for {} before you confirm. Their leave requests need someone to approve them.",
                unassigned.join(", ")
            )));
        }
        for (rid, to) in moves {
            sqlx::query(
                "update employee set manager_id = $2::uuid, version = version + 1 where id = $1::uuid",
            )
            .bind(&rid)
            .bind(&to)
            .execute(&mut *c)
            .await?;
            let row = (
                "employee",
                rid.clone(),
                "manager_id",
                Some(id.to_owned()),
                to,
                false,
            );
            history(c, user, &rid, vec![row]).await?;
        }
        for (request, ..) in leave {
            // checked and locked above, so a refusal is a bug: roll everything back
            crate::decide_leave::store::call_off(c, user, &request)
                .await?
                .map_err(sqlx::Error::Protocol)?;
        }
        let why = if note.is_empty() {
            reason.to_owned()
        } else {
            format!("{reason}: {note}")
        };
        sqlx::query(
            "update employee set end_date = $2::date, offboard_reason = $3, version = version + 1 where id = $1::uuid",
        )
        .bind(id)
        .bind(last)
        .bind(&why)
        .execute(&mut *c)
        .await?;
        let row = |field, new: &str| {
            (
                "employee",
                id.to_owned(),
                field,
                None,
                Some(new.to_owned()),
                false,
            )
        };
        history(
            c,
            user,
            id,
            vec![row("end_date", last), row("offboard_reason", &why)],
        )
        .await?;
        Ok(Ok(()))
    }

    /// HR cancels Employee `id`'s offboarding (`Offboard`), through their last day: clears the end
    /// date and reason, with Field history, in the caller's transaction. Leave it called off and
    /// Direct reports it moved stay as they are. Ok(Err) writes nothing.
    pub async fn cancel(
        c: &mut PgConnection,
        user: &str,
        id: &str,
    ) -> sqlx::Result<Result<(), String>> {
        if let Err(m) = crate::may(c, user, id, Action::Offboard).await? {
            return Ok(Err(m));
        }
        // as in `offboard`: one at a time per Company
        sqlx::query("select from company for update")
            .execute(&mut *c)
            .await?;
        let e = employee(c, id).await?;
        let Some(end) = e.end else {
            return Ok(Err(
                "They aren't leaving, so there is nothing to cancel.".to_owned()
            ));
        };
        if end < e.today {
            return Ok(Err(format!(
                "{}'s last day has passed, so the offboarding can't be cancelled.",
                e.first
            )));
        }
        let why: Option<String> =
            sqlx::query_scalar("select offboard_reason from employee where id = $1::uuid")
                .bind(id)
                .fetch_one(&mut *c)
                .await?;
        sqlx::query(
            "update employee set end_date = null, offboard_reason = null, version = version + 1 where id = $1::uuid",
        )
        .bind(id)
        .execute(&mut *c)
        .await?;
        let row = |field, old| ("employee", id.to_owned(), field, Some(old), None, false);
        let mut rows = vec![row("end_date", end)];
        rows.extend(why.map(|w| row("offboard_reason", w)));
        history(c, user, id, rows).await?;
        Ok(Ok(()))
    }

    /// Archives every Employee whose last day is over in the Company's time zone (TRD §9, §10):
    /// sets the Purge date, disables their login and ends their sessions, with Field history
    /// (`system`). Only those without a Purge date, so it's safe to repeat and catches up.
    // shortcut: runs hourly, so a login and the edits behind `delete_after` outlive the last day by up to an hour; check the date there if that matters
    pub async fn archive(c: &mut PgConnection) -> sqlx::Result<()> {
        sqlx::query(
            "with gone as (
                 update employee e set version = e.version + 1,
                        delete_after = (e.end_date + make_interval(months => co.retention_months))::date
                 from company co
                 where co.id = e.company_id and e.delete_after is null
                   and e.end_date < (now() at time zone co.time_zone)::date
                 returning e.id, e.company_id, e.delete_after
             ),
             off as (
                 update app_user u set disabled_at = now() from gone
                 where u.employee_id = gone.id and u.disabled_at is null
                 returning u.id, u.company_id, u.employee_id, u.disabled_at
             ),
             ended as (
                 delete from session s using app_user u, gone where u.id = s.user_id and u.employee_id = gone.id
             )
             insert into field_change (company_id, employee_id, entity, entity_id, field, new_value, source)
             select company_id, id, 'employee', id, 'delete_after', delete_after::text, 'system'::change_source from gone
             union all
             select company_id, employee_id, 'app_user', id, 'disabled_at', disabled_at::text, 'system' from off",
        )
        .execute(c)
        .await
        .map(|_| ())
    }

    /// Purges every Employee whose Purge date has come in the Company's time zone (TRD §9), and
    /// the Exports older than the Retention period. Their stored files go in the sweep that
    /// follows, since no Document points at them any more. Irreversible; safe to repeat.
    pub async fn purge(c: &mut PgConnection) -> sqlx::Result<()> {
        let gone: Vec<String> = sqlx::query_scalar(
            "select e.id::text from employee e join company co on co.id = e.company_id
             where e.company_id = current_setting('app.company_id')::uuid
               and e.delete_after <= (now() at time zone co.time_zone)::date
             for update of e",
        )
        .fetch_all(&mut *c)
        .await?;
        if !gone.is_empty() {
            // lets the append-only history go, for this transaction only
            sqlx::query("set local app.purge = 'on'")
                .execute(&mut *c)
                .await?;
            // what the delete doesn't cascade to: their row of an imported file, their approver's
            // Notifications, and archived reports kept longer, whose link would refuse the delete
            for sql in [
                "delete from import_row where employee_id = any ($1::uuid[])",
                "delete from notification where subject_type = 'leave_request'
                    and subject_id in (select id from leave_request where employee_id = any ($1::uuid[]))",
                "update employee set manager_id = null where manager_id = any ($1::uuid[])",
                "delete from employee where id = any ($1::uuid[])",
            ] {
                sqlx::query(sql).bind(&gone).execute(&mut *c).await?;
            }
        }
        // this and last month's stay whatever the Retention period: the inbox asks for them again
        // if they're missing, and the next Export is compared with them
        sqlx::query(
            "delete from payroll_export x using company co
             where co.id = x.company_id and x.company_id = current_setting('app.company_id')::uuid
               and x.exported_at < now() - make_interval(months => co.retention_months)
               and x.period_end < date_trunc('month', now() at time zone co.time_zone)::date - interval '1 month'",
        )
        .execute(c)
        .await
        .map(|_| ())
    }

    /// Who is Purged within 30 days, soonest first; None unless `user` may offboard.
    pub async fn deletions(
        c: &mut PgConnection,
        user: &str,
    ) -> sqlx::Result<Option<Vec<Deletion>>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::Offboard, &Target::Company).is_err() {
            return Ok(None);
        }
        let rows: Vec<(String, String, String, String, i32, String)> = sqlx::query_as(
            "select e.id::text, e.first_name || ' ' || e.last_name, e.end_date::text, e.delete_after::text,
                    e.delete_after - (now() at time zone co.time_zone)::date, co.date_format
             from employee e join company co on co.id = e.company_id
             where e.delete_after <= (now() at time zone co.time_zone)::date + 30
             order by e.delete_after, e.first_name, e.last_name",
        )
        .fetch_all(c)
        .await?;
        Ok(Some(
            rows.into_iter()
                .map(|(id, who, left, on, days_left, f)| Deletion {
                    id,
                    who,
                    left: date(&left, &f),
                    on: date(&on, &f),
                    days_left,
                })
                .collect(),
        ))
    }

    /// Who is leaving, soonest first, as (id, name, last day); None unless `user` may offboard.
    pub async fn leavers(
        c: &mut PgConnection,
        user: &str,
    ) -> sqlx::Result<Option<Vec<(String, String, String)>>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::Offboard, &Target::Company).is_err() {
            return Ok(None);
        }
        let rows: Vec<(String, String, String, String)> = sqlx::query_as(
            "select e.id::text, e.first_name || ' ' || e.last_name, e.end_date::text, co.date_format
             from employee e join company co on co.id = e.company_id
             where e.end_date >= (now() at time zone co.time_zone)::date
             order by e.end_date, e.first_name, e.last_name",
        )
        .fetch_all(c)
        .await?;
        Ok(Some(
            rows.into_iter()
                .map(|(id, name, end, f)| (id, name, date(&end, &f)))
                .collect(),
        ))
    }
}
