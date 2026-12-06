//! S14 Team leave calendar (#160): a month of who's off, pending told apart from approved by
//! word and border as well as colour, with Company holidays. Managers see their Direct reports;
//! HR admins see everyone and filter by team (a Manager's reports, design-system §11). Each bar
//! opens the request on S15. Plain links and a GET form, so it works without JavaScript.

use crate::leave::{MONTH_NAMES, WEEKDAYS, count, range};
use crate::{Failed, INPUT, INTERNAL, LABEL, Skeleton, failure, signed_in, signed_in_page};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, Serialize};

/// One request on the calendar: id, Leave type name, ISO first and last day, still pending.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Off {
    pub id: String,
    pub kind: String,
    pub start: String,
    pub end: String,
    pub pending: bool,
}

/// A row: an Employee and their pending and approved leave touching the month.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub leave: Vec<Off>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Calendar {
    /// The month's first day, ISO.
    pub month: String,
    /// The team shown: its Manager's Employee id, "" for everyone.
    pub team: String,
    /// HR's team filter as (Manager's Employee id, name); empty for a Manager.
    pub teams: Vec<(String, String)>,
    /// The User is an HR admin or a Manager, so the calendar is theirs to see.
    pub allowed: bool,
    pub date_format: String,
    /// Company holidays in the month as (day, name).
    pub holidays: Vec<(String, String)>,
    pub people: Vec<Person>,
}

/// S14 for `month` (`YYYY-MM`, "" for this one) and `team` (a Manager's Employee id, "" for everyone).
#[server]
pub async fn team_leave(
    #[server(default)] month: String,
    #[server(default)] team: String,
) -> Result<Calendar, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| store::month(c, &user, &month, &team).await)
        .await
        .map_err(|e| crate::internal("team leave", e))?;
    r.ok_or_else(|| ServerFnError::new("Sign in to see your team's leave."))
}

fn link(month: &str, team: &str) -> String {
    let m = &month[..7.min(month.len())];
    if team.is_empty() {
        format!("/leave?m={m}")
    } else {
        format!("/leave?m={m}&team={team}")
    }
}

const BAR: &str = "block truncate rounded-sm px-1.5 py-1 text-xs font-medium";
const APPROVED: &str = "bg-ink-2 text-surface";
const PENDING: &str = "border-[1.5px] border-dashed border-pending bg-pending-tint text-pending";

fn calendar(c: Calendar) -> impl IntoView + use<> {
    if !c.allowed {
        return view! {
            <h1 class="text-xl font-semibold text-ink">"Team leave"</h1>
            <p class="text-ink-2">"The team calendar is for managers and HR. You can request your own leave here."</p>
            <a class="btn pri justify-self-start" href="/leave/request">"Request leave"</a>
        }
        .into_any();
    }
    let first = count::day_number(&c.month).unwrap_or_default();
    let (y, m, _) = count::civil(first);
    let len = count::month_length(y, m);
    let iso = move |d: i64| format!("{y:04}-{m:02}-{d:02}");
    let last = iso(len);
    let month_title = |(y, m, _): (i64, i64, i64)| format!("{} {y}", MONTH_NAMES[(m - 1) as usize]);
    let title = month_title((y, m, 1));
    let (prev, next) = (count::civil(first - 1), count::civil(first + len));
    let prev_href = link(&format!("{:04}-{:02}", prev.0, prev.1), &c.team);
    let next_href = link(&format!("{:04}-{:02}", next.0, next.1), &c.team);
    let next_title = month_title(next);
    let fmt = c.date_format.clone();
    let holiday = |d: i64| {
        c.holidays
            .iter()
            .find(|h| h.0 == iso(d))
            .map(|h| h.1.clone())
    };
    let weekend = |d: i64| count::weekday(first + d - 1) >= 5;
    let shade = |d: i64| {
        if holiday(d).is_some() {
            "bg-surface-muted"
        } else if weekend(d) {
            "bg-bg"
        } else {
            ""
        }
    };

    let filter = (!c.teams.is_empty()).then(|| {
        let team = c.team.clone();
        let options = c
            .teams
            .iter()
            .map(|(id, name)| {
                view! { <option value=id.clone() selected=*id == team>{format!("{name}'s team")}</option> }
            })
            .collect_view();
        view! {
            <form method="get" action="/leave" class="flex flex-wrap items-end gap-2">
                <input type="hidden" name="m" value=c.month[..7].to_owned()/>
                <label class=LABEL>
                    "Team"
                    <select class=INPUT name="team">
                        <option value="" selected=c.team.is_empty()>"Everyone"</option>
                        {options}
                    </select>
                </label>
                <button type="submit" class="btn">"Show"</button>
            </form>
        }
    });
    let header = view! {
        <h1 class="text-xl font-semibold text-ink">"Team leave"</h1>
        <div class="flex flex-wrap items-end justify-between gap-3">
            <nav aria-label="Month" class="flex items-center gap-2">
                <a class="btn" href=prev_href aria-label="Previous month">"‹"</a>
                <h2 class="min-w-36 text-center text-md font-semibold text-ink">{title.clone()}</h2>
                <a class="btn" href=next_href.clone() aria-label="Next month">"›"</a>
            </nav>
            {filter}
        </div>
    };
    let holidays = (!c.holidays.is_empty()).then(|| {
        let list = c
            .holidays
            .iter()
            .map(|(d, n)| format!("{} {n}", crate::format::day_month(d, &fmt)))
            .collect::<Vec<_>>()
            .join(", ");
        view! { <p class="text-sm text-ink-2">"Company holidays: "{list}</p> }
    });

    if c.people.iter().all(|p| p.leave.is_empty()) {
        let text = if c.people.is_empty() {
            format!("No one on this calendar works here in {title}. Choose another month or team.")
        } else {
            format!("No one is off in {title}.")
        };
        return view! {
            {header}
            <div class="grid justify-items-start gap-3 rounded-lg border border-line bg-surface p-6">
                <p class="text-ink-2">{text}</p>
                <a class="btn" href=next_href>{format!("See {next_title}")}</a>
            </div>
            {holidays}
        }
        .into_any();
    }

    let heads = (1..=len)
        .map(|d| {
            let wd = WEEKDAYS[count::weekday(first + d - 1) as usize];
            let hol = holiday(d);
            let sr = hol.clone();
            view! {
                <th scope="col" class=format!("min-w-8 py-1 text-center text-xs font-medium text-ink-3 {}", shade(d)) title=hol.clone()>
                    <span aria-hidden="true">{&wd[..1]}</span><br/>{d}
                    {sr.map(|h| view! { <span class="sr-only">{format!(", {h}")}</span> })}
                </th>
            }
        })
        .collect_view();
    // coverage: how many are off on each working day
    let off = (1..=len)
        .map(|d| {
            let day = iso(d);
            let n = c
                .people
                .iter()
                .filter(|p| p.leave.iter().any(|o| o.start <= day && day <= o.end))
                .count();
            let n = (!weekend(d) && holiday(d).is_none() && n > 0).then_some(n);
            view! { <td class=format!("py-1 text-center text-xs font-medium text-ink-2 {}", shade(d))>{n}</td> }
        })
        .collect_view();
    let rows = c
        .people
        .iter()
        .map(|p| {
            let mut cells = Vec::new();
            let mut d = 1;
            while d <= len {
                let day = iso(d);
                let starts = p.leave.iter().find(|o| o.start.as_str().max(c.month.as_str()) == day);
                if let Some(o) = starts {
                    let end = o.end.as_str().min(last.as_str());
                    let n = first + d - 1;
                    let span = (count::day_number(end).unwrap_or(n) - n + 1).max(1);
                    let dates = range(&o.start, &o.end, &fmt);
                    // the visible words start the link's name, as screen reader users hear it
                    let (class, text, rest) = if o.pending {
                        (PENDING, format!("Pending · {}", o.kind), format!(" leave, {dates}"))
                    } else {
                        (APPROVED, o.kind.clone(), format!(" leave, {dates}, approved"))
                    };
                    let who = format!("{}, ", p.name);
                    cells.push(view! {
                        <td colspan=span class="px-0.5 py-1">
                            <a class=format!("{BAR} {class}") href=format!("/leave/requests/{}", o.id) >
                                <span class="sr-only">{who}</span>{text}<span class="sr-only">{rest}</span>
                            </a>
                        </td>
                    }.into_any());
                    d += span;
                } else {
                    cells.push(view! { <td class=shade(d)></td> }.into_any());
                    d += 1;
                }
            }
            view! {
                <tr class="border-t border-line-2">
                    <th scope="row" class="sticky left-0 z-10 whitespace-nowrap bg-surface px-3 py-1.5 text-left text-sm font-medium text-ink">{p.name.clone()}</th>
                    {cells}
                </tr>
            }
        })
        .collect_view();
    view! {
        {header}
        <ul class="flex flex-wrap gap-4 text-xs text-ink-2" aria-label="Key">
            <li><span class=format!("{BAR} {APPROVED}")>"Approved"</span></li>
            <li><span class=format!("{BAR} {PENDING}")>"Pending"</span></li>
            <li class="flex items-center gap-1.5"><span class="inline-block size-4 rounded-sm bg-surface-muted"></span>"Company holiday"</li>
        </ul>
        // inline-size containment keeps the wide grid from widening the page, and `relative` holds the
        // sr-only text inside it too; the grid scrolls instead (§13)
        <div role="region" aria-label=format!("Leave in {title}") tabindex="0"
            class="relative overflow-x-auto rounded-lg border border-line bg-surface [contain:inline-size]">
            <table class="w-full border-collapse">
                <thead>
                    <tr>
                        <th scope="col" class="sticky left-0 z-10 min-w-36 bg-surface px-3 text-left text-xs font-medium text-ink-3">"Person"</th>
                        {heads}
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
                <tfoot>
                    <tr class="border-t border-line">
                        <th scope="row" class="sticky left-0 z-10 bg-surface px-3 py-1.5 text-left text-xs font-medium text-ink-3">"Off"</th>
                        {off}
                    </tr>
                </tfoot>
            </table>
        </div>
        {holidays}
    }
    .into_any()
}

/// S14 at `/leave`: `?m=YYYY-MM` picks the month, `&team=` a Manager's team (HR).
#[component]
pub fn TeamLeave() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let q = use_query_map();
    let cal = Resource::new(
        move || {
            let q = q.read();
            (
                q.get("m").unwrap_or_default(),
                q.get("team").unwrap_or_default(),
            )
        },
        |(m, t)| team_leave(m, t),
    );
    view! {
        <Title text="Team leave — HRMS"/>
        <Transition fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match cal.await {
                    Ok(c) => calendar(c).into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| cal.refetch() page=true/> }.into_any()
                    }
                };
                signed_in_page(me.await, page)
            })}
        </Transition>
    }
}

#[cfg(feature = "ssr")]
pub mod store {
    use super::{Calendar, Off, Person};
    use crate::authorize::{Action, Role, Target, actor, authorize};
    use crate::leave::count;
    use sqlx::PgConnection;

    /// S14 for `user`: `month` (`YYYY-MM`, else this one) and HR's `team` filter. Everyone employed
    /// in the month whom the User may see (ViewTeamLeave), with their pending and approved leave.
    pub async fn month(
        c: &mut PgConnection,
        user: &str,
        month: &str,
        team: &str,
    ) -> sqlx::Result<Calendar> {
        let me = actor(c, user).await?;
        let hr = me.role == Role::HrAdmin;
        let (today, date_format, manager): (String, String, bool) = sqlx::query_as(
            "select (now() at time zone time_zone)::date::text, date_format,
                    exists (select from employee where manager_id = $1::uuid and delete_after is null)
             from company",
        )
        .bind(me.employee_id.to_string())
        .fetch_one(&mut *c)
        .await?;
        let asked = format!("{month}-01");
        let first = if month.len() == 7 && count::day_number(&asked).is_some() {
            asked
        } else {
            format!("{}-01", &today[..7])
        };
        let teams: Vec<(String, String)> = if hr {
            sqlx::query_as(
                "select m.id::text, m.first_name || ' ' || m.last_name from employee m
                 where m.delete_after is null
                   and exists (select from employee e where e.manager_id = m.id and e.delete_after is null)
                 order by 2",
            )
            .fetch_all(&mut *c)
            .await?
        } else {
            Vec::new()
        };
        let team = if teams.iter().any(|t| t.0 == team) {
            team
        } else {
            ""
        };
        let rows: Vec<(String, Option<String>, String)> = sqlx::query_as(
            "select e.id::text, e.manager_id::text, e.first_name || ' ' || e.last_name from employee e
             where e.delete_after is null and e.start_date < $1::date + interval '1 month'
               and (e.end_date is null or e.end_date >= $1::date)
               and ($2 = '' or e.manager_id::text = $2)
             order by e.first_name, e.last_name",
        )
        .bind(&first)
        .bind(team)
        .fetch_all(&mut *c)
        .await?;
        let seen: Vec<(String, String)> = rows
            .into_iter()
            .filter(|(id, manager, _)| {
                let (Ok(id), Ok(manager_id)) =
                    (id.parse(), manager.as_deref().map(str::parse).transpose())
                else {
                    return false;
                };
                authorize(
                    &me,
                    Action::ViewTeamLeave,
                    &Target::Employee { id, manager_id },
                )
                .is_ok()
            })
            .map(|(id, _, name)| (id, name))
            .collect();
        let ids: Vec<String> = seen.iter().map(|p| p.0.clone()).collect();
        let leave: Vec<(String, String, String, String, String, bool)> = sqlx::query_as(
            "select r.id::text, r.employee_id::text, t.name, r.start_date::text, r.end_date::text,
                    r.status = 'pending'
             from leave_request r join leave_type t on t.id = r.leave_type_id
             where r.employee_id::text = any($1) and r.status in ('pending', 'approved')
               and daterange(r.start_date, r.end_date, '[]') && daterange($2::date, ($2::date + interval '1 month')::date)
             order by r.start_date",
        )
        .bind(&ids)
        .bind(&first)
        .fetch_all(&mut *c)
        .await?;
        let holidays = sqlx::query_as(
            "select day::text, name from holiday
             where day >= $1::date and day < $1::date + interval '1 month' order by day",
        )
        .bind(&first)
        .fetch_all(&mut *c)
        .await?;
        let people = seen
            .into_iter()
            .map(|(id, name)| Person {
                name,
                leave: leave
                    .iter()
                    .filter(|l| l.1 == id)
                    .map(|(rid, _, kind, start, end, pending)| Off {
                        id: rid.clone(),
                        kind: kind.clone(),
                        start: start.clone(),
                        end: end.clone(),
                        pending: *pending,
                    })
                    .collect(),
            })
            .collect();
        Ok(Calendar {
            month: first,
            team: team.to_owned(),
            teams,
            allowed: hr || manager,
            date_format,
            holidays,
            people,
        })
    }
}
