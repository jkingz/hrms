//! Deciding leave (#153, F3, S7, S15, TRD §6, §11). Pending leave waits in the inbox of whoever
//! decides it: the approver on record, which is the Employee's Manager when they sent it, or HR
//! when they had none (flagged "missing manager"). S15 shows one request in any state; the
//! approver approves it, or declines it with a reason, and the Employee is notified in the same
//! transaction. Balances follow on their own: they sum approved days.

use crate::{Alert, Failed, INPUT, INTERNAL, LABEL, Skeleton, failure, signed_in, signed_in_page};
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use serde::{Deserialize, Serialize};

/// One leave request as the inbox and S15 show it, dates already in the Company's format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    pub employee: String,
    pub who: String,
    pub first: String,
    pub title: String,
    /// The Leave type's name
    pub kind: String,
    pub dates: String,
    pub days: f64,
    pub unpaid: f64,
    pub status: String,
    pub note: Option<String>,
    pub requested: String,
    /// The approver on record, by name; None when it went to HR.
    pub approver: Option<String>,
    /// The Leave year's Balance before → after this request, with the year; None when
    /// Untracked, or when the request no longer counts (declined, withdrawn, cancelled).
    pub balance: Option<(f64, f64, i64)>,
    /// Others on the team with pending or approved leave on these dates: (name, dates, status).
    pub overlap: Vec<(String, String, String)>,
    /// Status history, oldest first: (what happened, on which day).
    pub history: Vec<(String, String)>,
    /// Whether the asking User may approve or decline it now.
    pub can_decide: bool,
}

/// The inbox's leave: pending requests waiting on the signed-in User, oldest first.
#[server]
pub async fn leave_queue() -> Result<Vec<Request>, ServerFnError> {
    crate::auth::in_session(async |c, user| store::queue(c, &user).await)
        .await
        .map_err(|e| crate::internal("leave queue", e))?
        .ok_or_else(|| ServerFnError::new("Sign in to see your inbox."))
}

/// How many requests wait on the signed-in User: the rail's count for a Manager.
#[server]
pub async fn leave_count() -> Result<i64, ServerFnError> {
    crate::auth::in_session(async |c, user| store::count(c, &user).await)
        .await
        .map_err(|e| crate::internal("leave count", e))?
        .ok_or_else(|| ServerFnError::new("Sign in to see your inbox."))
}

/// S15: one request, for its approver, HR or the Employee it belongs to.
#[server]
pub async fn leave_request(id: String) -> Result<Option<Request>, ServerFnError> {
    crate::auth::in_session(async |c, user| store::detail(c, &user, &id).await)
        .await
        .map_err(|e| crate::internal("leave request", e))?
        .ok_or_else(|| ServerFnError::new("Sign in to see this request."))
}

/// The approver's decision on request `id`: `verdict` is "approve", or "decline" with the
/// `reason` the Employee will see. Returns what happened, for the toast.
#[server]
pub async fn decide_leave(
    id: String,
    verdict: String,
    #[server(default)] reason: String,
) -> Result<String, ServerFnError> {
    let verb = if verdict == "decline" {
        "decline"
    } else {
        "approve"
    };
    let r = crate::auth::in_session(async |c, user| {
        store::decide(c, &user, &id, verdict == "approve", reason.trim()).await
    })
    .await
    .map_err(|e| {
        crate::internal("decide leave", e);
        ServerFnError::new(format!(
            "Couldn't {verb}: something went wrong on our side. Nothing was changed. Try again in a minute."
        ))
    })?;
    match r {
        Some(Ok(done)) => Ok(done),
        Some(Err(why)) => Err(ServerFnError::new(why)),
        None => Err(ServerFnError::new("Sign in to decide leave.")),
    }
}

/// A day count with its noun: "1 working day", "4 working days".
pub(crate) fn working(n: f64) -> String {
    format!(
        "{} working day{}",
        crate::leave::days(n),
        if n == 1.0 { "" } else { "s" }
    )
}

/// S15's body for one request: who and what, the facts the decision needs, its history, and
/// Approve and Decline when the User may decide it. Each button is its own form, so it works
/// without JavaScript.
#[component]
pub fn LeavePane(r: Request, decide: ServerAction<DecideLeave>) -> impl IntoView {
    let pending = move || decide.pending().get();
    let open = r.status == "pending";
    let state = match r.status.as_str() {
        "pending" => match &r.approver {
            Some(m) if !r.can_decide => view! {
                <p class="rounded-md bg-bg px-4 py-2.5 text-sm text-ink-2">"Waiting for "<b class="font-semibold text-ink">{m.clone()}</b>{format!(", {}'s manager.", r.first)}</p>
            }.into_any(),
            Some(_) => ().into_any(),
            None => view! {
                <div class="grid gap-1 rounded-md border border-pending-line bg-pending-tint px-4 py-3 text-sm">
                    <b class="font-semibold text-ink">{format!("{} has no manager, so this request came to HR.", r.first)}</b>
                    <p class="text-ink-2">"Assign one so their next request goes to them. "
                        <a class="font-medium underline" href=format!("/people/{}", r.employee)>"Assign a manager"</a></p>
                </div>
            }.into_any(),
        },
        "approved" => view! { <p class="rounded-md bg-ok-tint px-4 py-2.5 text-sm font-medium text-ok">"Approved."</p> }.into_any(),
        "declined" => view! { <p class="rounded-md bg-danger-tint px-4 py-2.5 text-sm font-medium text-danger">"Declined."</p> }.into_any(),
        "cancelled" => view! { <p class="rounded-md bg-bg px-4 py-2.5 text-sm font-medium text-ink-2">"Cancelled. Its days went back to the balance."</p> }.into_any(),
        _ => view! { <p class="rounded-md bg-bg px-4 py-2.5 text-sm font-medium text-ink-2">{format!("Withdrawn by {}.", r.first)}</p> }.into_any(),
    };
    let days = if r.unpaid > 0.0 {
        format!(
            "{}, {} unpaid",
            working(r.days),
            crate::leave::days(r.unpaid)
        )
    } else {
        working(r.days)
    };
    let overlap = if r.overlap.is_empty() {
        view! { <dd>"Nobody else on the team is off"</dd> }.into_any()
    } else {
        let list = r.overlap.iter().map(|(who, dates, status)| {
            view! { <li>{format!("{who}, {dates}")}{(status == "pending").then_some(" (pending)")}</li> }
        }).collect_view();
        view! { <dd class="font-medium text-pending"><ul>{list}</ul></dd> }.into_any()
    };
    let balance = r.balance.map(|(before, after, year)| view! {
        <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]">
            <dt class="text-ink-2">{format!("{} balance", r.kind)}</dt>
            <dd class="font-medium text-ink">
                {crate::leave::days(before)}" "<span class="text-ink-3" aria-label="becomes">"→"</span>" "
                {format!("{} day{} left for {year}", crate::leave::days(after), if after == 1.0 { "" } else { "s" })}
            </dd>
        </div>
    });
    let history = r.history.iter().map(|(what, on)| view! {
        <li class="grid"><b class="font-medium text-ink">{what.clone()}</b><small class="text-xs text-ink-3">{on.clone()}</small></li>
    }).collect_view();
    let field = |verdict: &'static str, id: String| {
        view! {
            <input type="hidden" name="id" value=id/>
            <input type="hidden" name="verdict" value=verdict/>
        }
    };
    let reason_label = format!("Reason, which {} will see", r.first);
    let (approve_fields, decline_fields) = (
        field("approve", r.id.clone()),
        field("decline", r.id.clone()),
    );
    let actions = (open && r.can_decide).then(|| {
        view! {
            <div class="flex flex-wrap items-start gap-2 border-t border-line px-6 py-4">
                <ActionForm action=decide attr:novalidate=true>
                    {approve_fields}
                    <button type="submit" class="btn pri" disabled=pending aria-busy=move || pending().to_string()>"Approve"</button>
                </ActionForm>
                <ActionForm action=decide attr:novalidate=true attr:class="grid gap-2">
                    {decline_fields}
                    <details class="grid gap-2">
                        <summary class="btn cursor-pointer">"Decline…"</summary>
                        <label class=LABEL>
                            {reason_label}
                            <textarea class=INPUT name="reason" rows="3" maxlength="500"></textarea>
                        </label>
                        <button type="submit" class="btn justify-self-start" disabled=pending>"Decline"</button>
                    </details>
                </ActionForm>
            </div>
        }
    });
    view! {
        <article class="max-w-190 rounded-lg border border-line bg-surface" aria-labelledby="pane-h">
            <div class="border-b border-line px-6 py-4">
                <h2 id="pane-h" class="text-xl font-semibold text-ink">{format!("{} · {} leave", r.who, r.kind)}</h2>
                <p class="mt-1 text-ink-2">
                    {(!r.title.is_empty()).then(|| format!("{} · ", r.title))}{format!("requested {}", r.requested)}
                    " · "<a class="font-medium underline" href=format!("/people/{}", r.employee)>"Open profile"</a>
                </p>
            </div>
            <div class="grid gap-4 px-6 py-4">
                {state}
                <dl class="grid gap-3">
                    <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]"><dt class="text-ink-2">"Dates"</dt><dd class="font-medium text-ink">{r.dates.clone()}</dd></div>
                    <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]"><dt class="text-ink-2">"Working days"</dt><dd class="font-medium text-ink">{days}</dd></div>
                    <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]"><dt class="text-ink-2">"Who else is off"</dt>{overlap}</div>
                    {balance}
                    {r.note.clone().map(|n| view! {
                        <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]"><dt class="text-ink-2">{format!("Note from {}", r.first)}</dt><dd class="text-ink">{n}</dd></div>
                    })}
                </dl>
                <section aria-labelledby=format!("hist-{}", r.id)>
                    <h3 id=format!("hist-{}", r.id) class="mb-2 text-sm font-medium text-ink-3">"History"</h3>
                    <ol class="grid gap-2">{history}</ol>
                </section>
                <Alert message=Signal::derive(move || failure(decide.value().get()))/>
            </div>
            {actions}
        </article>
    }
}

/// S15 on its own page, `/leave/requests/:id`: where a notification or a link to one request lands.
#[component]
pub fn LeaveRequestPage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let params = use_params_map();
    let decide = expect_context::<ServerAction<DecideLeave>>();
    let request = Resource::new(
        move || {
            (
                params.read().get("id").unwrap_or_default(),
                decide.version().get(),
            )
        },
        |(id, _)| leave_request(id),
    );
    view! {
        <Title text="Leave request — HRMS"/>
        <Transition fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match request.await {
                    Ok(Some(r)) => view! {
                        <h1 class="text-xl font-semibold text-ink">"Leave request"</h1>
                        {move || decide.value().get().and_then(Result::ok).map(|done| view! {
                            <p role="status" class="max-w-190 rounded-sm bg-ok-tint px-3 py-2 text-sm text-ok">{done}</p>
                        })}
                        <LeavePane r decide/>
                    }.into_any(),
                    Ok(None) => view! {
                        <h1 class="text-xl font-semibold text-ink">"This request isn't here"</h1>
                        <p class="text-ink-2">"It may have been withdrawn, or it isn't yours to see."</p>
                        <a class="btn justify-self-start" href="/">"Back to inbox"</a>
                    }.into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| request.refetch() page=true/> }.into_any()
                    }
                };
                signed_in_page(me.await, page)
            })}
        </Transition>
    }
}

#[cfg(feature = "ssr")]
pub mod store {
    use super::Request;
    use crate::authorize::{Action, Actor, Role, Target, actor, authorize};
    use crate::format::date;
    use crate::leave::range;
    use sqlx::PgConnection;

    const GONE: &str = "This request isn't here any more. Reload to see the inbox now.";
    const DECIDED: &str = "This request was decided or withdrawn already. Reload to see it now.";
    const NOT_YOURS: &str = "Only the approver on record can decide this request.";
    const NO_REASON: &str = "Couldn't decline: give a reason, which the Employee will see.";
    const LONG_REASON: &str = "Couldn't decline: keep the reason to 500 characters.";

    /// Whose request, and who approves it: (employee, approver).
    type Owner = (String, Option<String>);

    /// The User may decide leave of `employee` whose approver on record is `approver`: that
    /// approver, or HR when there is none. HR deciding another approver's request is an Override.
    // shortcut: HR deciding a request that waits on a Manager is the Override (#154), refused here until then
    fn may_decide(me: &Actor, (employee, approver): &Owner) -> bool {
        let (Ok(id), Ok(manager_id)) = (
            employee.parse::<uuid::Uuid>(),
            approver
                .as_deref()
                .map(str::parse::<uuid::Uuid>)
                .transpose(),
        ) else {
            return false;
        };
        let target = Target::Employee { id, manager_id };
        authorize(me, Action::DecideLeave, &target).is_ok()
            && (manager_id == Some(me.employee_id)
                || (manager_id.is_none() && me.role == Role::HrAdmin))
    }

    /// The asking User may see this request on S15: they may decide it, they're HR, or it's theirs.
    fn may_see(me: &Actor, owner: &Owner) -> bool {
        me.role == Role::HrAdmin || owner.0 == me.employee_id.to_string() || may_decide(me, owner)
    }

    /// How many pending requests wait on `user`: theirs to approve, plus HR's with no approver.
    pub async fn count(c: &mut PgConnection, user: &str) -> sqlx::Result<i64> {
        let me = actor(c, user).await?;
        sqlx::query_scalar(
            "select count(*) from leave_request r where r.status = 'pending'
               and (r.approver_id = $1::uuid or (r.approver_id is null and $2))",
        )
        .bind(me.employee_id.to_string())
        .bind(me.role == Role::HrAdmin)
        .fetch_one(c)
        .await
    }

    /// The inbox's leave for `user`, oldest first.
    // shortcut: one detail query set per item; fine at 200 Employees, batch it if inboxes grow
    pub async fn queue(c: &mut PgConnection, user: &str) -> sqlx::Result<Vec<Request>> {
        let me = actor(c, user).await?;
        let ids: Vec<String> = sqlx::query_scalar(
            "select r.id::text from leave_request r where r.status = 'pending'
               and (r.approver_id = $1::uuid or (r.approver_id is null and $2))
             order by r.created_at",
        )
        .bind(me.employee_id.to_string())
        .bind(me.role == Role::HrAdmin)
        .fetch_all(&mut *c)
        .await?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.extend(detail(c, user, &id).await?);
        }
        Ok(out)
    }

    /// S15's request `id`, or None when it isn't there or the User may not see it.
    pub async fn detail(
        c: &mut PgConnection,
        user: &str,
        id: &str,
    ) -> sqlx::Result<Option<Request>> {
        let me = actor(c, user).await?;
        type Row = (
            String,
            Option<String>,
            String,
            String,
            String,
            String,
            String,
            String,
            f64,
            f64,
            String,
            Option<String>,
            String,
            Option<String>,
            String,
            String,
        );
        let row: Option<Row> = sqlx::query_as(
            "select r.employee_id::text, r.approver_id::text, e.first_name || ' ' || e.last_name, e.first_name,
                    coalesce(e.job_title, ''), t.name, r.start_date::text, r.end_date::text,
                    r.days::float8, r.unpaid_days::float8, r.status::text, r.note,
                    (r.created_at at time zone co.time_zone)::date::text,
                    (select m.first_name || ' ' || m.last_name from employee m where m.id = r.approver_id),
                    co.date_format, r.leave_type_id::text
             from leave_request r join employee e on e.id = r.employee_id
             join leave_type t on t.id = r.leave_type_id join company co on co.id = r.company_id
             where r.id::text = $1",
        )
        .bind(id)
        .fetch_optional(&mut *c)
        .await?;
        let Some((
            employee,
            approver_id,
            who,
            first,
            title,
            kind,
            start,
            end,
            days,
            unpaid,
            status,
            note,
            requested,
            approver,
            fmt,
            type_id,
        )) = row
        else {
            return Ok(None);
        };
        let owner = (employee.clone(), approver_id);
        if !may_see(&me, &owner) {
            return Ok(None);
        }
        let year: i64 = start[..4].parse().unwrap_or_default();
        // the days this request takes from its first Leave year's Balance
        let this: f64 = sqlx::query_scalar(
            "select coalesce(sum(days - unpaid_days), 0)::float8 from leave_request_month
             where request_id::text = $1 and extract(year from month) = $2",
        )
        .bind(id)
        .bind(year as i32)
        .fetch_one(&mut *c)
        .await?;
        let kind_now = crate::leave::store::balances(c, &employee, year)
            .await?
            .into_iter()
            .find(|b| b.type_id == type_id);
        let balance = kind_now
            .and_then(|b| b.left())
            .and_then(|left| match status.as_str() {
                "pending" => Some((left, left - this, year)),
                "approved" => Some((left + this, left, year)),
                _ => None,
            });
        // the team: the same Manager, or with none, the same Department
        let overlap: Vec<(String, String, String, String)> = sqlx::query_as(
            "select o.first_name || ' ' || o.last_name, x.start_date::text, x.end_date::text, x.status::text
             from leave_request r join employee e on e.id = r.employee_id
             join leave_request x on x.id <> r.id and x.employee_id <> r.employee_id
                  and x.status in ('pending', 'approved')
                  and daterange(x.start_date, x.end_date, '[]') && daterange(r.start_date, r.end_date, '[]')
             join employee o on o.id = x.employee_id
             where r.id::text = $1
               and (o.manager_id = e.manager_id or (e.manager_id is null and o.department_id = e.department_id))
             order by x.start_date",
        )
        .bind(id)
        .fetch_all(&mut *c)
        .await?;
        let reason: Option<String> =
            sqlx::query_scalar("select decision_reason from leave_request where id::text = $1")
                .bind(id)
                .fetch_one(&mut *c)
                .await?;
        let history: Vec<(String, String, String)> = sqlx::query_as(
            "select f.new_value, coalesce(f.changed_by_name, 'Someone'),
                    (f.changed_at at time zone co.time_zone)::date::text
             from field_change f join company co on co.id = f.company_id
             where f.entity = 'leave_request' and f.entity_id::text = $1 and f.field = 'status'
             order by f.changed_at, f.id",
        )
        .bind(id)
        .fetch_all(&mut *c)
        .await?;
        let history = history
            .into_iter()
            .map(|(s, by, on)| {
                let what = match s.as_str() {
                    "pending" => format!("Requested by {by}"),
                    "approved" => format!("Approved by {by}"),
                    "declined" => match &reason {
                        Some(why) => format!("Declined by {by}: {why}"),
                        None => format!("Declined by {by}"),
                    },
                    "withdrawn" => format!("Withdrawn by {by}"),
                    other => format!("{} by {by}", capitalise(other)),
                };
                (what, date(&on, &fmt))
            })
            .collect();
        Ok(Some(Request {
            id: id.to_owned(),
            can_decide: status == "pending" && may_decide(&me, &owner),
            employee,
            who,
            first,
            title,
            kind,
            dates: range(&start, &end, &fmt),
            days,
            unpaid,
            status,
            note,
            requested: date(&requested, &fmt),
            approver,
            balance,
            overlap: overlap
                .into_iter()
                .map(|(n, s, e, st)| (n, range(&s, &e, &fmt), st))
                .collect(),
            history,
        }))
    }

    fn capitalise(s: &str) -> String {
        let mut c = s.chars();
        c.next()
            .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
    }

    /// A request being decided: employee, approver, status, first name, Leave type, start, end,
    /// the Company's date format.
    type Held = (
        String,
        Option<String>,
        String,
        String,
        String,
        String,
        String,
        String,
    );

    /// The approver approves request `id`, or declines it with `reason`. Writes the decision,
    /// its Field history and the Employee's Notification in the caller's transaction. Ok(Err)
    /// carries the message the approver sees; nothing was written then.
    pub async fn decide(
        c: &mut PgConnection,
        user: &str,
        id: &str,
        approve: bool,
        reason: &str,
    ) -> sqlx::Result<Result<String, String>> {
        let me = actor(c, user).await?;
        // locked, so two approvers can't both decide it
        let row: Option<Held> = sqlx::query_as(
            "select r.employee_id::text, r.approver_id::text, r.status::text, e.first_name,
                        t.name, r.start_date::text, r.end_date::text, co.date_format
                 from leave_request r join employee e on e.id = r.employee_id
                 join leave_type t on t.id = r.leave_type_id join company co on co.id = r.company_id
                 where r.id::text = $1 for update of r",
        )
        .bind(id)
        .fetch_optional(&mut *c)
        .await?;
        let Some((employee, approver, status, first, kind, start, end, fmt)) = row else {
            return Ok(Err(GONE.into()));
        };
        if !may_decide(&me, &(employee, approver)) {
            return Ok(Err(NOT_YOURS.into()));
        }
        if status != "pending" {
            return Ok(Err(DECIDED.into()));
        }
        if !approve && reason.is_empty() {
            return Ok(Err(NO_REASON.into()));
        }
        if !approve && reason.chars().count() > 500 {
            return Ok(Err(LONG_REASON.into()));
        }
        let new = if approve { "approved" } else { "declined" };
        let reason = (!approve).then_some(reason);
        sqlx::query(
            "update leave_request set status = $2::leave_status, decided_by = $3::uuid, decided_at = now(),
                    decision_reason = $4
             where id::text = $1",
        )
        .bind(id)
        .bind(new)
        .bind(user)
        .bind(reason)
        .execute(&mut *c)
        .await?;
        sqlx::query(
            "insert into field_change (company_id, employee_id, entity, entity_id, field, old_value, new_value,
                                       source, changed_by, changed_by_name)
             select r.company_id, r.employee_id, 'leave_request', r.id, f.field, f.old, f.new,
                    'manual', u.id, e.first_name || ' ' || e.last_name
             from leave_request r
             join app_user u on u.id = $2::uuid join employee e on e.id = u.employee_id
             cross join lateral (values ('status', 'pending', r.status::text),
                                        ('decision_reason', null, r.decision_reason)) f(field, old, new)
             where r.id::text = $1 and f.new is not null",
        )
        .bind(id)
        .bind(user)
        .execute(&mut *c)
        .await?;
        let dates = range(&start, &end, &fmt);
        let body = match reason {
            Some(why) => format!("{kind} leave, {dates}, declined: {why}"),
            None => format!("{kind} leave, {dates}, approved."),
        };
        // an Employee without a login has no Notifications to read
        sqlx::query(
            "insert into notification (company_id, user_id, kind, subject_type, subject_id, body)
             select r.company_id, u.id, 'leave_' || r.status::text, 'leave_request', r.id, $2
             from leave_request r join app_user u on u.employee_id = r.employee_id
             where r.id::text = $1",
        )
        .bind(id)
        .bind(body)
        .execute(c)
        .await?;
        let verb = if approve { "Approved" } else { "Declined" };
        Ok(Ok(format!("{verb} {first}'s leave, {dates}")))
    }
}
