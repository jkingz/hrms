//! Deciding leave (#153, F3, S7, S15, TRD §6, §11). Pending leave waits in the inbox of whoever
//! decides it: the approver on record, which is the Employee's Manager when they sent it, or HR
//! when they had none (flagged "missing manager"). S15 shows one request in any state; the
//! approver approves it, or declines it with a reason, and the Employee is notified in the same
//! transaction. Balances follow on their own: they sum approved days. An HR admin may decide
//! instead of another approver, or change the dates (the Override, #154): the approver on
//! record is told too, and S15's history says so.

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
    /// ISO first and last day, for Edit dates.
    pub start: String,
    pub end: String,
    pub days: f64,
    pub unpaid: f64,
    /// The Company's number format, for `days` and `unpaid`.
    pub number_format: String,
    pub status: String,
    pub note: Option<String>,
    pub requested: String,
    /// The approver on record, by name; None when it went to HR.
    pub approver: Option<String>,
    /// The approver on record's login is disabled, so it waits on HR instead (#159).
    pub approver_disabled: bool,
    /// The Leave year's Balance before → after this request, with the year; None when
    /// Untracked, or when the request no longer counts (declined, withdrawn, cancelled).
    pub balance: Option<(f64, f64, i64)>,
    /// Others on the team with pending or approved leave on these dates: (name, dates, status).
    pub overlap: Vec<(String, String, String)>,
    /// Status history, oldest first: (what happened, on which day).
    pub history: Vec<(String, String)>,
    /// Whether the asking User may approve or decline it now.
    pub can_decide: bool,
    /// They would decide it as HR, instead of the approver on record (the Override).
    pub overriding: bool,
    /// They may change its dates: HR, while it is pending or approved.
    pub can_redate: bool,
    /// What they may do to call it off now: "withdraw" it while pending, "cancel" it while
    /// approved and not started (#155). The Employee themselves, or HR.
    pub call_off: Option<String>,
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

/// The approver's decision on request `id`: `verdict` is "approve", "decline" with the
/// `reason` the Employee will see, or "redate" to `from`–`to` (ISO) with the reason, which
/// approves it (HR). Returns what happened, for the toast.
#[server]
pub async fn decide_leave(
    id: String,
    verdict: String,
    #[server(default)] reason: String,
    #[server(default)] from: String,
    #[server(default)] to: String,
) -> Result<String, ServerFnError> {
    let verb = match verdict.as_str() {
        "decline" => "decline",
        "redate" => "change the dates",
        "withdraw" => "withdraw",
        "cancel" => "cancel",
        _ => "approve",
    };
    let r = crate::auth::in_session(async |c, user| {
        if verdict == "redate" {
            store::redate(c, &user, &id, &from, &to, reason.trim()).await
        } else if matches!(verdict.as_str(), "withdraw" | "cancel") {
            store::call_off(c, &user, &id).await
        } else {
            store::decide(c, &user, &id, verdict == "approve", reason.trim()).await
        }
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
pub(crate) fn working(n: f64, number_format: &str) -> String {
    format!(
        "{} working day{}",
        crate::leave::days(n, number_format),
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
            Some(m) if r.approver_disabled => view! {
                <p class="grid gap-1 rounded-md border border-pending-line bg-pending-tint px-4 py-3 text-sm">
                    <b class="font-semibold text-ink">{format!("{m}'s login is disabled, so this request came to HR.")}</b>
                </p>
            }.into_any(),
            Some(m) if !r.can_decide => view! {
                <p class="rounded-md bg-bg px-4 py-2.5 text-sm text-ink-2">"Waiting for "<b class="font-semibold text-ink">{m.clone()}</b>{format!(", {}'s manager.", r.first)}</p>
            }.into_any(),
            Some(m) if r.overriding => {
                let first = m.split(' ').next().unwrap_or_default().to_owned();
                view! {
                    <p class="rounded-md bg-bg px-4 py-2.5 text-sm text-ink-2">"Waiting for "<b class="font-semibold text-ink">{m.clone()}</b>
                        {format!(", {}'s manager. You can decide instead. {first} will see that you did.", r.first)}</p>
                }.into_any()
            }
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
    let nf = &r.number_format;
    let days = if r.unpaid > 0.0 {
        format!(
            "{}, {} unpaid",
            working(r.days, nf),
            crate::leave::days(r.unpaid, nf)
        )
    } else {
        working(r.days, nf)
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
                {crate::leave::days(before, nf)}" "<span class="text-ink-3" aria-label="becomes">"→"</span>" "
                {format!("{} day{} left for {year}", crate::leave::days(after, nf), if after == 1.0 { "" } else { "s" })}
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
    let decide_forms = (open && r.can_decide).then(|| {
        view! {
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
        }
    });
    let hint = match &r.approver {
        Some(m) => format!(
            "{} and {m} see this note. The change is logged in {}'s history",
            r.first, r.first
        ),
        None => format!(
            "{} sees this note. The change is logged in their history",
            r.first
        ),
    };
    let hint_id = format!("redate-{}", r.id);
    let (redate_id, start, end) = (r.id.clone(), r.start.clone(), r.end.clone());
    let redate_form = r.can_redate.then(|| {
        view! {
            <ActionForm action=decide attr:novalidate=true attr:class="grid gap-2">
                <input type="hidden" name="id" value=redate_id/>
                <input type="hidden" name="verdict" value="redate"/>
                <details class="grid gap-3">
                    <summary class="btn cursor-pointer">"Edit dates…"</summary>
                    <div class="grid gap-3 rounded-md border border-action-line bg-action-tint p-3.5">
                        <div class="grid gap-3 sm:grid-cols-2">
                            <label class=LABEL>"First day"<input class=INPUT type="date" name="from" value=start/></label>
                            <label class=LABEL>"Last day"<input class=INPUT type="date" name="to" value=end/></label>
                        </div>
                        <label class=LABEL>
                            "Why you're changing it"
                            <textarea class=INPUT name="reason" rows="3" maxlength="500" aria-describedby=hint_id.clone()></textarea>
                            <span id=hint_id class="text-xs font-normal text-ink-3">{hint}</span>
                        </label>
                        <button type="submit" class="btn pri justify-self-start" disabled=pending>
                            {if open { "Save change and approve" } else { "Save change" }}
                        </button>
                    </div>
                </details>
            </ActionForm>
        }
    });
    let call_off_id = r.id.clone();
    let whom = r.approver.clone().unwrap_or_else(|| "HR".into());
    let call_off = r.call_off.clone().map(|how| {
        let (open_label, go, note) = if how == "cancel" {
            ("Cancel leave…", "Cancel leave", format!("Its days go back to the balance, and {whom} is told."))
        } else {
            ("Withdraw request…", "Withdraw request", format!("It leaves {whom}'s inbox. A new request can be sent any time."))
        };
        view! {
            <ActionForm action=decide attr:novalidate=true attr:class="grid gap-2">
                <input type="hidden" name="id" value=call_off_id/>
                <input type="hidden" name="verdict" value=how/>
                <details class="grid gap-2">
                    <summary class="btn cursor-pointer">{open_label}</summary>
                    <p class="text-sm text-ink-2">{note}</p>
                    <button type="submit" class="btn justify-self-start" disabled=pending>{go}</button>
                </details>
            </ActionForm>
        }
    });
    let actions =
        (decide_forms.is_some() || redate_form.is_some() || call_off.is_some()).then(|| {
            view! {
                <div class="flex flex-wrap items-start gap-2 border-t border-line px-6 py-4">
                    {decide_forms}
                    {redate_form}
                    {call_off}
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
    const ONLY_HR: &str = "Only HR admins can change the dates of leave.";
    const NO_WHY: &str = "Couldn't change the dates: say why, which the Employee will see.";
    const LONG_WHY: &str = "Couldn't change the dates: keep the reason to 500 characters.";
    const SAME: &str = "These are the dates already. Choose new ones, or approve it as it is.";
    const NOT_THEIRS: &str =
        "Only the Employee themselves, or HR, can withdraw or cancel this leave.";
    const STARTED: &str =
        "This leave has started, so it can't be cancelled. Ask HR to change its dates.";
    const NO_REASON: &str = "Couldn't decline: give a reason, which the Employee will see.";
    const ARCHIVED: &str =
        "This person has left, so their leave can't be changed. Their record is read-only.";
    const LONG_REASON: &str = "Couldn't decline: keep the reason to 500 characters.";

    /// Whose request, and who approves it: (employee, approver).
    type Owner = (String, Option<String>);

    /// The request's Target: its Employee, with the approver on record in the Manager's place.
    fn target((employee, approver): &Owner) -> Option<Target> {
        Some(Target::Employee {
            id: employee.parse().ok()?,
            manager_id: approver.as_deref().map(str::parse).transpose().ok()?,
        })
    }

    /// How the User may decide leave of `employee` whose approver on record is `approver`:
    /// Some(false) as that approver (HR when there is none), Some(true) as HR instead of another
    /// approver (the Override), None not at all.
    fn decides_as(me: &Actor, owner: &Owner) -> Option<bool> {
        let target = target(owner)?;
        let Target::Employee { manager_id, .. } = target else {
            return None;
        };
        if manager_id == Some(me.employee_id) || (manager_id.is_none() && me.role == Role::HrAdmin)
        {
            authorize(me, Action::DecideLeave, &target)
                .ok()
                .map(|_| false)
        } else {
            authorize(me, Action::OverrideLeave, &target)
                .ok()
                .map(|_| true)
        }
    }

    fn may_decide(me: &Actor, owner: &Owner) -> bool {
        decides_as(me, owner).is_some()
    }

    /// The Employee calls off their own leave (CancelLeave); HR anyone's (OverrideLeave).
    fn may_call_off(me: &Actor, owner: &Owner) -> bool {
        target(owner).is_some_and(|t| {
            authorize(me, Action::CancelLeave, &t).is_ok()
                || authorize(me, Action::OverrideLeave, &t).is_ok()
        })
    }

    /// Leave from `start` (ISO) has started: it's today or earlier in the Company's time zone.
    async fn started(c: &mut PgConnection, start: &str) -> sqlx::Result<bool> {
        sqlx::query_scalar("select $1::date <= (now() at time zone time_zone)::date from company")
            .bind(start)
            .fetch_one(c)
            .await
    }

    /// Whether `employee` is archived, so their leave can't be changed or called off. Leave still
    /// pending then can be decided: their last Pay period waits on it.
    async fn archived(c: &mut PgConnection, employee: &str) -> sqlx::Result<bool> {
        sqlx::query_scalar("select delete_after is not null from employee where id::text = $1")
            .bind(employee)
            .fetch_one(c)
            .await
    }

    fn may_redate(me: &Actor, owner: &Owner) -> bool {
        target(owner).is_some_and(|t| authorize(me, Action::EditLeaveDates, &t).is_ok())
    }

    /// A Notification about request `id` for its Employee, or with `approver` for its approver on
    /// record; nothing for someone without a login.
    async fn tell(
        c: &mut PgConnection,
        id: &str,
        approver: bool,
        kind: &str,
        body: &str,
    ) -> sqlx::Result<()> {
        sqlx::query(
            "insert into notification (company_id, user_id, kind, subject_type, subject_id, body)
             select r.company_id, u.id, $3, 'leave_request', r.id, $4
             from leave_request r
             join app_user u on u.employee_id = case when $2 then r.approver_id else r.employee_id end
             where r.id::text = $1",
        )
        .bind(id)
        .bind(approver)
        .bind(kind)
        .bind(body)
        .execute(c)
        .await
        .map(|_| ())
    }

    /// The asking User may see this request on S15: they may decide it, they're HR, or it's theirs.
    fn may_see(me: &Actor, owner: &Owner) -> bool {
        me.role == Role::HrAdmin || owner.0 == me.employee_id.to_string() || may_decide(me, owner)
    }

    /// How many pending requests wait on `user`: theirs to approve, plus HR's with no approver
    /// or one whose login is disabled (#159).
    pub async fn count(c: &mut PgConnection, user: &str) -> sqlx::Result<i64> {
        let me = actor(c, user).await?;
        sqlx::query_scalar(
            "select count(*) from leave_request r where r.status = 'pending'
               and (r.approver_id = $1::uuid and not exists (select 1 from app_user a where a.employee_id = r.approver_id and a.disabled_at is not null)
                    or $2 and (r.approver_id is null or exists (select 1 from app_user a where a.employee_id = r.approver_id and a.disabled_at is not null)))",
        )
        .bind(me.employee_id.to_string())
        .bind(me.role == Role::HrAdmin)
        .fetch_one(c)
        .await
    }

    /// The inbox's leave for `user`, oldest first.
    pub async fn queue(c: &mut PgConnection, user: &str) -> sqlx::Result<Vec<Request>> {
        let me = actor(c, user).await?;
        let ids: Vec<String> = sqlx::query_scalar(
            "select r.id::text from leave_request r where r.status = 'pending'
               and (r.approver_id = $1::uuid and not exists (select 1 from app_user a where a.employee_id = r.approver_id and a.disabled_at is not null)
                    or $2 and (r.approver_id is null or exists (select 1 from app_user a where a.employee_id = r.approver_id and a.disabled_at is not null)))
             order by r.created_at",
        )
        .bind(me.employee_id.to_string())
        .bind(me.role == Role::HrAdmin)
        .fetch_all(&mut *c)
        .await?;
        details(c, &me, &ids).await
    }

    /// S15's request `id`, or None when it isn't there or the User may not see it.
    pub async fn detail(
        c: &mut PgConnection,
        user: &str,
        id: &str,
    ) -> sqlx::Result<Option<Request>> {
        let me = actor(c, user).await?;
        Ok(details(c, &me, &[id.to_owned()]).await?.pop())
    }

    /// A request as stored, with what its Employee, Leave type and Company add.
    #[derive(sqlx::FromRow)]
    struct Stored {
        id: String,
        employee: String,
        approver_id: Option<String>,
        who: String,
        first: String,
        title: String,
        kind: String,
        type_id: String,
        first_day: String,
        last_day: String,
        days: f64,
        unpaid: f64,
        status: String,
        note: Option<String>,
        reason: Option<String>,
        requested: String,
        approver: Option<String>,
        approver_disabled: bool,
        /// The days it takes from its first Leave year's Balance
        takes: f64,
        started: bool,
        archived: bool,
        date_format: String,
        number_format: String,
    }

    /// Each of `ids` that is there and that `me` may see, in that order, in as many queries for
    /// a whole inbox as for one request (TRD §13).
    async fn details(
        c: &mut PgConnection,
        me: &Actor,
        ids: &[String],
    ) -> sqlx::Result<Vec<Request>> {
        let mut found: Vec<Stored> = sqlx::query_as(
            "select r.id::text, r.employee_id::text as employee, r.approver_id::text,
                    e.first_name || ' ' || e.last_name as who, e.first_name as first,
                    coalesce(e.job_title, '') as title, t.name as kind, r.leave_type_id::text as type_id,
                    r.start_date::text as first_day, r.end_date::text as last_day,
                    r.days::float8, r.unpaid_days::float8 as unpaid, r.status::text, r.note,
                    r.decision_reason as reason,
                    (r.created_at at time zone co.time_zone)::date::text as requested,
                    (select m.first_name || ' ' || m.last_name from employee m where m.id = r.approver_id) as approver,
                    exists (select 1 from app_user a where a.employee_id = r.approver_id
                            and a.disabled_at is not null) as approver_disabled,
                    (select coalesce(sum(m.days - m.unpaid_days), 0)::float8 from leave_request_month m
                     where m.request_id = r.id
                       and extract(year from m.month) = extract(year from r.start_date)) as takes,
                    r.start_date <= (now() at time zone co.time_zone)::date as started,
                    e.delete_after is not null as archived, co.date_format, co.number_format
             from leave_request r join employee e on e.id = r.employee_id
             join leave_type t on t.id = r.leave_type_id join company co on co.id = r.company_id
             where r.id::text = any($1)
             order by array_position($1, r.id::text)",
        )
        .bind(ids)
        .fetch_all(&mut *c)
        .await?;
        found.retain(|r| may_see(me, &(r.employee.clone(), r.approver_id.clone())));
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
        let year = |r: &Stored| r.first_day[..4].parse::<i64>().unwrap_or_default();
        let whose: Vec<(&str, i64)> = found
            .iter()
            .map(|r| (r.employee.as_str(), year(r)))
            .collect();
        let balances = crate::leave::store::balances_of(c, &whose).await?;
        // the team: the same Manager, or with none, the same Department
        let overlaps: Vec<(String, String, String, String, String)> = sqlx::query_as(
            "select r.id::text, o.first_name || ' ' || o.last_name, x.start_date::text, x.end_date::text, x.status::text
             from leave_request r join employee e on e.id = r.employee_id
             join leave_request x on x.id <> r.id and x.employee_id <> r.employee_id
                  and x.status in ('pending', 'approved')
                  and daterange(x.start_date, x.end_date, '[]') && daterange(r.start_date, r.end_date, '[]')
             join employee o on o.id = x.employee_id
             where r.id::text = any($1)
               and (o.manager_id = e.manager_id or (e.manager_id is null and o.department_id = e.department_id))
             order by x.start_date",
        )
        .bind(&ids)
        .fetch_all(&mut *c)
        .await?;
        // status changes, and each change of dates with its reason (written together, so they
        // share a changed_at); `instead` when HR decided in the approver on record's place
        let lines: Vec<Line> = sqlx::query_as(
            "select r.id::text, f.field, f.old_value, f.new_value, coalesce(f.changed_by_name, 'Someone'),
                    (f.changed_at at time zone co.time_zone)::date::text,
                    r.approver_id is not null and u.employee_id is distinct from r.approver_id
             from field_change f join company co on co.id = f.company_id
             join leave_request r on r.id = f.entity_id
             left join app_user u on u.id = f.changed_by
             where f.entity = 'leave_request' and r.id::text = any($1)
               and f.field in ('status', 'start_date', 'end_date', 'override_reason')
             order by f.changed_at, f.id",
        )
        .bind(&ids)
        .fetch_all(&mut *c)
        .await?;
        Ok(found
            .iter()
            .map(|r| {
                let owner = (r.employee.clone(), r.approver_id.clone());
                let fmt = &r.date_format;
                let status = r.status.as_str();
                let year = year(r);
                let left = balances
                    .iter()
                    .find(|(e, y, b)| *e == r.employee && *y == year && b.type_id == r.type_id)
                    .and_then(|(.., b)| b.left());
                Request {
                    id: r.id.clone(),
                    can_decide: status == "pending" && may_decide(me, &owner),
                    overriding: status == "pending" && decides_as(me, &owner) == Some(true),
                    can_redate: !r.archived
                        && matches!(status, "pending" | "approved")
                        && may_redate(me, &owner),
                    call_off: match status {
                        _ if r.archived => None,
                        "pending" if may_call_off(me, &owner) => Some("withdraw".into()),
                        "approved" if may_call_off(me, &owner) && !r.started => {
                            Some("cancel".into())
                        }
                        _ => None,
                    },
                    start: r.first_day.clone(),
                    end: r.last_day.clone(),
                    employee: r.employee.clone(),
                    who: r.who.clone(),
                    first: r.first.clone(),
                    title: r.title.clone(),
                    kind: r.kind.clone(),
                    dates: range(&r.first_day, &r.last_day, fmt),
                    days: r.days,
                    unpaid: r.unpaid,
                    number_format: r.number_format.clone(),
                    status: r.status.clone(),
                    note: r.note.clone(),
                    requested: date(&r.requested, fmt),
                    approver: r.approver.clone(),
                    approver_disabled: r.approver_disabled,
                    balance: left.and_then(|left| match status {
                        "pending" => Some((left, left - r.takes, year)),
                        "approved" => Some((left + r.takes, left, year)),
                        _ => None,
                    }),
                    overlap: overlaps
                        .iter()
                        .filter(|o| o.0 == r.id)
                        .map(|(_, n, s, e, st)| (n.clone(), range(s, e, fmt), st.clone()))
                        .collect(),
                    history: history(r, lines.iter().filter(|l| l.0 == r.id)),
                }
            })
            .collect())
    }

    /// A Field history row of a request: the request, field, was, new, who, on which day, and
    /// whether HR decided instead of the approver on record.
    type Line = (
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        String,
        bool,
    );

    /// The status history of `r`, from its rows oldest first.
    fn history<'a>(r: &Stored, lines: impl Iterator<Item = &'a Line>) -> Vec<(String, String)> {
        let fmt = &r.date_format;
        let mut history = Vec::new();
        let (mut from, mut to) = ((None, None), (None, None));
        for (_, field, old, new, by, on, instead) in lines {
            let on = date(on, fmt);
            let by_hr = match (&r.approver, instead) {
                (Some(a), true) => format!("{by} (HR), instead of {a}"),
                _ => by.clone(),
            };
            let what = match (field.as_str(), new.as_deref().unwrap_or_default()) {
                ("start_date", _) => {
                    from = (old.as_deref(), new.as_deref());
                    continue;
                }
                ("end_date", _) => {
                    to = (old.as_deref(), new.as_deref());
                    continue;
                }
                ("override_reason", why) => match (&from, &to) {
                    ((Some(s0), Some(s1)), (Some(e0), Some(e1))) => format!(
                        "Dates changed by {by} from {} to {}: {why}",
                        range(s0, e0, fmt),
                        range(s1, e1, fmt)
                    ),
                    _ => format!("Dates changed by {by}: {why}"),
                },
                (_, "pending") => format!("Requested by {by}"),
                (_, "approved") => format!("Approved by {by_hr}"),
                (_, "declined") => match &r.reason {
                    Some(why) => format!("Declined by {by_hr}: {why}"),
                    None => format!("Declined by {by_hr}"),
                },
                (_, "withdrawn") => format!("Withdrawn by {by}"),
                (_, other) => format!("{} by {by}", capitalise(other)),
            };
            history.push((what, on));
        }
        history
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
        let Some(instead) = decides_as(&me, &(employee, approver)) else {
            return Ok(Err(NOT_YOURS.into()));
        };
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
        tell(c, id, false, &format!("leave_{new}"), &body).await?;
        let verb = if approve { "Approved" } else { "Declined" };
        if instead {
            let me_name = name(c, &me).await?;
            let what = format!(
                "{me_name} {} {first}'s {kind} leave, {dates}, instead of you.",
                verb.to_lowercase()
            );
            tell(c, id, true, "leave_overridden", &what).await?;
        }
        Ok(Ok(format!("{verb} {first}'s leave, {dates}")))
    }

    /// Withdraws pending request `id`, or Cancels it while approved and not started (#155); its
    /// days return to the Balance, which sums approved days only. Writes Field history, tells
    /// the approver on record of a Cancel, and the Employee when HR did it. Ok(Err) writes nothing.
    pub async fn call_off(
        c: &mut PgConnection,
        user: &str,
        id: &str,
    ) -> sqlx::Result<Result<String, String>> {
        let me = actor(c, user).await?;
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
        let own = employee == me.employee_id.to_string();
        let approver_is_me = approver.as_deref() == Some(me.employee_id.to_string().as_str());
        let gone = archived(c, &employee).await?;
        if !may_call_off(&me, &(employee, approver)) {
            return Ok(Err(NOT_THEIRS.into()));
        }
        if gone {
            return Ok(Err(ARCHIVED.into()));
        }
        let new = match status.as_str() {
            "pending" => "withdrawn",
            "approved" if started(c, &start).await? => return Ok(Err(STARTED.into())),
            "approved" => "cancelled",
            _ => return Ok(Err(DECIDED.into())),
        };
        sqlx::query("update leave_request set status = $2::leave_status where id::text = $1")
            .bind(id)
            .bind(new)
            .execute(&mut *c)
            .await?;
        sqlx::query(
            "insert into field_change (company_id, employee_id, entity, entity_id, field, old_value, new_value,
                                       source, changed_by, changed_by_name)
             select r.company_id, r.employee_id, 'leave_request', r.id, 'status', $3, r.status::text,
                    $4::change_source, u.id, e.first_name || ' ' || e.last_name
             from leave_request r join app_user u on u.id = $2::uuid join employee e on e.id = u.employee_id
             where r.id::text = $1",
        )
        .bind(id)
        .bind(user)
        .bind(&status)
        .bind(if own { "self_service" } else { "manual" })
        .execute(&mut *c)
        .await?;
        let dates = range(&start, &end, &fmt);
        let me_name = name(c, &me).await?;
        if new == "cancelled" && !approver_is_me {
            let what = if own {
                format!("{me_name} cancelled their {kind} leave, {dates}.")
            } else {
                format!("{me_name} (HR) cancelled {first}'s {kind} leave, {dates}.")
            };
            tell(c, id, true, "leave_cancelled", &what).await?;
        }
        if !own {
            let what = format!("{kind} leave, {dates}, {new} by {me_name}.");
            tell(c, id, false, &format!("leave_{new}"), &what).await?;
        }
        let verb = if new == "withdrawn" {
            "Withdrew"
        } else {
            "Cancelled"
        };
        let whose = if own {
            "your".to_owned()
        } else {
            format!("{first}'s")
        };
        Ok(Ok(format!("{verb} {whose} leave, {dates}")))
    }

    async fn name(c: &mut PgConnection, me: &Actor) -> sqlx::Result<String> {
        sqlx::query_scalar(
            "select first_name || ' ' || last_name from employee where id = $1::uuid",
        )
        .bind(me.employee_id.to_string())
        .fetch_one(c)
        .await
    }

    /// HR changes pending or approved request `id` to `from`–`to` (ISO) because of `reason`,
    /// which approves it (EditLeaveDates). The days, Unpaid days and month split are recounted
    /// under E2's rules; days beyond the Balance go unpaid where the Leave type allows it.
    /// Writes the request, its months, Field history and Notifications for the Employee and,
    /// when it's someone else, the approver on record. Ok(Err) leaves nothing written.
    pub async fn redate(
        c: &mut PgConnection,
        user: &str,
        id: &str,
        from: &str,
        to: &str,
        reason: &str,
    ) -> sqlx::Result<Result<String, String>> {
        use crate::leave::store::{Refusal, plan};
        let me = actor(c, user).await?;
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
        let owner = (employee.clone(), approver.clone());
        if !may_redate(&me, &owner) {
            return Ok(Err(ONLY_HR.into()));
        }
        if archived(c, &employee).await? {
            return Ok(Err(ARCHIVED.into()));
        }
        if !matches!(status.as_str(), "pending" | "approved") {
            return Ok(Err(DECIDED.into()));
        }
        if reason.is_empty() {
            return Ok(Err(NO_WHY.into()));
        }
        if reason.chars().count() > 500 {
            return Ok(Err(LONG_WHY.into()));
        }
        if (from, to) == (start.as_str(), end.as_str()) {
            return Ok(Err(SAME.into()));
        }
        let type_id: String =
            sqlx::query_scalar("select leave_type_id::text from leave_request where id::text = $1")
                .bind(id)
                .fetch_one(&mut *c)
                .await?;
        // its own days must not count against the new dates, so they go first; a refusal undoes that
        sqlx::query("savepoint redate").execute(&mut *c).await?;
        sqlx::query("delete from leave_request_month where request_id::text = $1")
            .bind(id)
            .execute(&mut *c)
            .await?;
        let p = match plan(c, &employee, &type_id, from, to, Some(id)).await? {
            Ok(p)
                if p.counted > 0
                    && p.overlap.is_none()
                    && (p.short == 0 || p.kind.overflow_as_unpaid) =>
            {
                p
            }
            other => {
                let why = match other {
                    Err(Refusal::NoSuchType) => format!("{kind} leave isn't offered any more."),
                    Err(Refusal::AfterLastDay(day)) => {
                        format!("{first}'s last day is {}.", crate::format::date(&day, &fmt))
                    }
                    Err(_) => "choose a first and a last day.".to_owned(),
                    Ok(p) => match p.overlap {
                        Some((_, s, e)) => {
                            format!("{first} already has leave on {}.", range(&s, &e, &fmt))
                        }
                        None if p.counted == 0 => {
                            "these days are all weekends or holidays.".to_owned()
                        }
                        None => {
                            let left: f64 =
                                p.years.iter().filter_map(|y| y.1).map(|l| l.max(0.0)).sum();
                            let nf: String =
                                sqlx::query_scalar("select number_format from company")
                                    .fetch_one(&mut *c)
                                    .await?;
                            format!(
                                "{first} has {} days left, and these dates need {}.",
                                crate::leave::days(left, &nf),
                                p.counted
                            )
                        }
                    },
                };
                sqlx::query("rollback to savepoint redate")
                    .execute(&mut *c)
                    .await?;
                return Ok(Err(format!("Couldn't change the dates: {why}")));
            }
        };
        for (year, ..) in &p.years {
            sqlx::query(
                "insert into leave_allowance (company_id, employee_id, leave_type_id, year, allowance)
                 select r.company_id, r.employee_id, t.id, $2, t.yearly_allowance
                 from leave_request r join leave_type t on t.id = r.leave_type_id
                 where r.id::text = $1 and t.yearly_allowance is not null
                 on conflict do nothing",
            )
            .bind(id)
            .bind(*year as i16)
            .execute(&mut *c)
            .await?;
        }
        // Field history from the old row and the new values, then the new values
        sqlx::query(
            "insert into field_change (company_id, employee_id, entity, entity_id, field, old_value, new_value,
                                       source, changed_by, changed_by_name)
             select r.company_id, r.employee_id, 'leave_request', r.id, f.field, f.old, f.new,
                    'manual', u.id, e.first_name || ' ' || e.last_name
             from leave_request r
             join app_user u on u.id = $2::uuid join employee e on e.id = u.employee_id
             cross join lateral (values (1, 'start_date', r.start_date::text, $3),
                                        (2, 'end_date', r.end_date::text, $4),
                                        (3, 'days', r.days::text, $5::numeric(6, 2)::text),
                                        (4, 'unpaid_days', r.unpaid_days::text, $6::numeric(6, 2)::text),
                                        (5, 'override_reason', null, $7),
                                        (6, 'status', r.status::text, 'approved')) f(n, field, old, new)
             -- both days always, so the history can say from what to what
             where r.id::text = $1 and (f.old is distinct from f.new or f.n <= 2)
             order by f.n",
        )
        .bind(id)
        .bind(user)
        .bind(from)
        .bind(to)
        .bind(p.counted as i32)
        .bind(p.unpaid as i32)
        .bind(reason)
        .execute(&mut *c)
        .await?;
        sqlx::query(
            "update leave_request set start_date = $2::date, end_date = $3::date, days = $4, unpaid_days = $5,
                    status = 'approved', decided_by = $6::uuid, decided_at = now()
             where id::text = $1",
        )
        .bind(id)
        .bind(from)
        .bind(to)
        .bind(p.counted as i32)
        .bind(p.unpaid as i32)
        .bind(user)
        .execute(&mut *c)
        .await?;
        for (month, days, unpaid) in &p.months {
            sqlx::query(
                "insert into leave_request_month (company_id, request_id, month, days, unpaid_days)
                 select company_id, id, $2::date, $3, $4 from leave_request where id::text = $1",
            )
            .bind(id)
            .bind(month)
            .bind(*days as i32)
            .bind(*unpaid as i32)
            .execute(&mut *c)
            .await?;
        }
        let dates = range(from, to, &fmt);
        let and = if status == "pending" {
            " and approved"
        } else {
            ""
        };
        tell(
            c,
            id,
            false,
            "leave_redated",
            &format!("{kind} leave changed to {dates}{and}: {reason}"),
        )
        .await?;
        if approver.is_some() && approver != Some(me.employee_id.to_string()) {
            let me_name = name(c, &me).await?;
            let who: String = sqlx::query_scalar(
                "select e.first_name || ' ' || e.last_name from leave_request r join employee e on e.id = r.employee_id
                 where r.id::text = $1",
            )
            .bind(id)
            .fetch_one(&mut *c)
            .await?;
            let body = format!(
                "{me_name} changed {who}'s {kind} leave to {dates}{and}, instead of you: {reason}"
            );
            tell(c, id, true, "leave_overridden", &body).await?;
        }
        Ok(Ok(format!("Changed {first}'s leave to {dates}{and}")))
    }
}
