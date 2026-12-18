//! S7 Inbox, HR's home (#98, TRD §11): computed on each load, nothing stored. Its items are rows of
//! finished imports that didn't become Employees, fixed here one at a time; leave waiting on the
//! User (#153), which for HR is leave from Employees with no Manager; and proposed changes to
//! approve (#108). A Manager's home is the same inbox with their Direct reports' leave only.
//! HR's also pins a Pay period waiting for its Export (#194), linking to S16, and reminds of each
//! Employee Purged within 30 days (#206) and each Document expiring within 30 days (#207).
//! With nothing to fix, home is the S3 setup checklist until setup is done, then "You're up to date";
//! `?item=setup` opens the checklist from the queue. Chips and groups follow S7 (#104).

use crate::Expiring;
use crate::decide_leave::{DecideLeave, LeavePane, Request};
use crate::offboard::Deletion;
use crate::payroll::{Due, Pinned};
use crate::{Alert, INPUT, INTERNAL, LABEL, failure};
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A row of a finished import that didn't become an Employee. `fields` are the file's matched
/// fields as (key, label, value, problem or ""); `other` are problems no field shows.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RowToFix {
    pub job: String,
    pub filename: String,
    pub row: i32,
    pub who: String,
    pub fields: Vec<(String, String, String, String)>,
    pub other: Vec<String>,
}

/// One proposed change waiting for HR, as S7 shows it: whose, what and when, `was` and `new` as
/// shown (dates in the Company's format), and the last change to that record ("" when none).
/// A Change request of several (`count` > 1) is one item: `id` is the request's, opening S12.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Approval {
    pub id: String,
    pub count: usize,
    /// A Bank and ID change (#111): `was` and `new` are masked, and `new` has its own Reveal.
    pub sensitive: bool,
    /// An upload (#112): (Proposed change, whether it's an image to preview, whether its kind
    /// is sensitive). It opens S12, like a request of several.
    pub file: Option<(String, bool, bool)>,
    pub employee: String,
    pub who: String,
    pub first: String,
    pub title: String,
    pub label: String,
    pub was: Option<String>,
    pub new: Option<String>,
    pub sent: String,
    pub last: String,
    /// When the record changed after the Employee sent this: who changed it, and its value now.
    pub conflict: Option<(String, String)>,
}

#[cfg(feature = "ssr")]
const ONLY_HR: &str = "Only HR admins can use the inbox.";

/// Reveal (TRD §4) of a sent Proposed change to Bank and ID (#111), for HR. The view is logged
/// and committed before the value is returned; if the log write fails, nothing is.
#[server]
pub async fn reveal_change(item: String) -> Result<String, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| crate::decide::reveal(c, &user, &item).await)
        .await
        .map_err(|e| crate::internal("reveal change", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("This change can't be revealed. Reload to see it now."))
}

/// A Proposed change's new Bank and ID value: masked, with its Reveal (#111). The revealed
/// value lives only here, so it's gone once the page is left (TRD §4).
#[component]
pub(crate) fn RevealNew(item: String, label: String, masked: Option<String>) -> impl IntoView {
    let reveal = ServerAction::<RevealChange>::new();
    let error = Signal::derive(move || failure(reveal.value().get()));
    let value = move || match (reveal.value().get().and_then(Result::ok), masked.clone()) {
        (Some(v), _) => view! { <span>{v}</span> }.into_any(),
        (None, None) => view! { <span>"not set"</span> }.into_any(),
        (None, Some(m)) => {
            let hidden = m
                .strip_prefix("•••• ")
                .map_or("Hidden".to_owned(), |t| format!("Hidden, ends in {t}"));
            let item = item.clone();
            view! {
                <span class="mask" role="img" aria-label=hidden>{m}</span>
                <button type="button" class="btn sm ml-2"
                    aria-label=format!("Reveal the new {}. Your name is logged", label.to_lowercase())
                    disabled=move || reveal.pending().get()
                    on:click=move |_| { reveal.dispatch(RevealChange { item: item.clone() }); }>
                    "Reveal"
                </button>
            }
            .into_any()
        }
    };
    view! { <span>{value}</span><Alert message=error/> }
}

/// The rows to fix, for whoever may import; an error for anyone else.
#[server]
pub async fn rows_to_fix() -> Result<Vec<RowToFix>, ServerFnError> {
    crate::auth::in_session(async |c, user| crate::import::to_fix(c, &user).await)
        .await
        .map_err(|e| crate::internal("rows to fix", e))?
        .flatten()
        .ok_or_else(|| ServerFnError::new(ONLY_HR))
}

/// Saves one row's corrections. Some((id, name)) when it became an Employee, None when it still
/// has problems (they are saved with it).
#[server]
pub async fn fix_import_row(
    job: String,
    row: i32,
    #[server(default)] values: BTreeMap<String, String>,
) -> Result<Option<(String, String)>, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        crate::import::fix(c, &user, &job, row, &values).await
    })
    .await
    .map_err(|e| crate::internal("fix import row", e))?;
    match r {
        Some(Ok(id)) => {
            let v = |k: &str| values.get(k).map_or("", |v| v.trim());
            let who = format!("{} {}", v("first_name"), v("last_name"));
            Ok(id.map(|id| (id, who.trim().to_owned())))
        }
        Some(Err("gone")) => Err(ServerFnError::new(
            "This row was fixed already, or its import is gone. Reload to see the inbox now.",
        )),
        _ => Err(ServerFnError::new(ONLY_HR)),
    }
}

/// The item count on the rail's Inbox link, for HR admins; an error for anyone else.
#[server]
pub async fn inbox_count() -> Result<i64, ServerFnError> {
    crate::auth::in_session(async |c, user| {
        let imports = crate::import::to_fix_count(c, &user).await?;
        let changes = crate::decide::count(c, &user).await?;
        let leave = crate::decide_leave::store::count(c, &user).await?;
        let payroll = crate::payroll::store::due(c, &user, None).await?;
        let payroll = payroll.map_or(0, |d| d.len() as i64);
        let deletions = crate::offboard::store::deletions(c, &user).await?;
        let deletions = deletions.map_or(0, |d| d.len() as i64);
        let expiring = crate::documents::expiring(c, &user).await?;
        let expiring = expiring.map_or(0, |d| d.len() as i64);
        Ok(imports
            .zip(changes)
            .map(|(a, b)| a + b + leave + payroll + deletions + expiring))
    })
    .await
    .map_err(|e| crate::internal("inbox count", e))?
    .flatten()
    .ok_or_else(|| ServerFnError::new(ONLY_HR))
}

/// The proposed changes waiting for HR, for HR admins; an error for anyone else.
#[server]
pub async fn approvals() -> Result<Vec<Approval>, ServerFnError> {
    crate::auth::in_session(async |c, user| crate::decide::pending(c, &user).await)
        .await
        .map_err(|e| crate::internal("approvals", e))?
        .flatten()
        .ok_or_else(|| ServerFnError::new(ONLY_HR))
}

/// HR's decision on one proposed change: `verdict` is "approve", "decline" (with the `note` the
/// Employee will see) or "undo". Returns (the item, what happened, whether it can be undone).
#[server]
pub async fn decide_change(
    item: String,
    verdict: String,
    #[server(default)] note: String,
    // "on" from Approve anyway: the record changed after the Employee sent this (#110)
    #[server(default)] anyway: Option<String>,
) -> Result<(String, String, bool), ServerFnError> {
    let failed = |why: &str| {
        let verb = if verdict == "undo" { "undo" } else { &verdict };
        ServerFnError::new(format!(
            "Couldn't {verb}: {why} Nothing was changed. Select {} to try again.",
            match verdict.as_str() {
                "decline" => "Decline",
                "undo" => "Undo",
                _ => "Approve",
            }
        ))
    };
    let r = crate::auth::in_session(async |c, user| {
        crate::decide::decide(c, &user, &item, &verdict, &note, anyway.is_some()).await
    })
    .await
    .map_err(|e| {
        crate::internal("decide change", e);
        failed("something went wrong on our side.")
    })?;
    match r.flatten() {
        Some(Ok((text, undoable))) => Ok((item, text, undoable)),
        Some(Err(m)) => Err(failed(&m)),
        None => Err(ServerFnError::new(ONLY_HR)),
    }
}

/// Item types in chip order: the `?type=` value, its chip label and its queue group.
const KINDS: [(&str, &str, &str); 5] = [
    ("payroll", "Payroll", "Pinned"),
    ("imports", "Imports", "Blocking"),
    ("leave", "Leave", "Leave requests"),
    ("approvals", "Approvals", "Approvals"),
    ("reminders", "Reminders", "Reminders"),
];

/// The split queue and pane: chips, then the queue (Pay periods to export, then imports with rows to fix, then leave, then
/// proposed changes, then Documents expiring and who is Purged soon), then the setup checklist
/// while it's unfinished. `due`, `rows`, `leave`, `approvals`, `expiring` and `deletions` are never all empty. For HR, leave with no Manager is Blocking; a Manager's
/// leave is its own group.
#[component]
pub fn Inbox(
    due: Vec<Due>,
    rows: Vec<RowToFix>,
    leave: Vec<Request>,
    approvals: Vec<Approval>,
    expiring: Vec<Expiring>,
    deletions: Vec<Deletion>,
    item: Option<String>,
    kind: Option<String>,
    setup_done: bool,
    hr: bool,
    fix: ServerAction<FixImportRow>,
    decide: ServerAction<DecideChange>,
    decide_leave: ServerAction<DecideLeave>,
) -> impl IntoView {
    let mut jobs: Vec<(String, String, usize)> = vec![];
    for r in &rows {
        match jobs.iter_mut().find(|j| j.0 == r.job) {
            Some(j) => j.2 += 1,
            None => jobs.push((r.job.clone(), r.filename.clone(), 1)),
        }
    }
    let kind = kind.filter(|k| KINDS.iter().any(|(t, ..)| t == k));
    let (pinned, imports, leaves, changes) = (due.len(), jobs.len(), leave.len(), approvals.len());
    let reminders = expiring.len() + deletions.len();
    // a type filter hides the other kinds' items, and the pane follows the first one left
    let show = |t: &str| kind.as_deref().is_none_or(|k| k == t);
    let (show_due, show_jobs, show_leave) = (show("payroll"), show("imports"), show("leave"));
    let (show_changes, show_reminders) = (show("approvals"), show("reminders"));
    let ids = jobs
        .iter()
        .filter(|_| show_jobs)
        .map(|j| &j.0)
        .chain(leave.iter().filter(|_| show_leave).map(|r| &r.id))
        .chain(
            approvals
                .iter()
                .filter(|a| show_changes && a.count == 1)
                .map(|a| &a.id),
        )
        .chain(expiring.iter().filter(|_| show_reminders).map(|d| &d.id))
        .chain(deletions.iter().filter(|_| show_reminders).map(|d| &d.id))
        .collect::<Vec<_>>();
    let selected = ids
        .iter()
        .find(|id| Some(**id) == item.as_ref())
        .or(ids.first())
        .map(|id| (*id).clone())
        .unwrap_or_default();
    let n = pinned + imports + leaves + changes + reminders;
    let summary = if n == 1 {
        "1 thing needs you.".to_owned()
    } else {
        format!("{n} things need you, most urgent first.")
    };
    let chip = "inline-flex min-h-7 items-center rounded-sm border border-line bg-surface px-2.5 text-sm font-medium \
        text-ink-2 aria-[current=true]:border-ink aria-[current=true]:bg-ink aria-[current=true]:text-surface";
    let chips = std::iter::once(("", "All", n))
        .chain(KINDS.iter().zip([pinned, imports, leaves, changes, reminders]).map(|((t, label, _), c)| (*t, *label, c)))
        .filter(|(_, _, count)| *count > 0)
        .map(|(t, label, count)| {
            let href = if t.is_empty() { "/".to_owned() } else { format!("/?type={t}") };
            let current = kind.as_deref().unwrap_or("") == t;
            view! { <a class=chip href=href aria-current=current.then_some("true")>{format!("{label} {count}")}</a> }
        })
        .collect_view();
    let prefix = kind
        .as_ref()
        .map_or(String::new(), |k| format!("type={k}&"));
    let failed = move || {
        matches!(fix.value().get(), Some(Err(_)))
            || matches!(decide.value().get(), Some(Err(_)))
            || matches!(decide_leave.value().get(), Some(Err(_)))
    };
    let item_class = "grid w-full gap-0.5 border-t border-line-2 px-5 py-3 hover:bg-surface-hover \
        aria-[current=true]:bg-action-tint aria-[current=true]:shadow-[inset_0_0_0_1.5px_var(--color-action)]";
    // a Pay period has no pane: its item opens S16
    let due_queue = due
        .iter()
        .filter(|_| show_due)
        .map(|d| {
            let (title, when) = due_text(d);
            view! {
                <li><a class=item_class href=format!("/payroll?m={}", d.month)>
                    <b class="font-medium">{title}</b>
                    <span class="text-sm text-ink-2">{when}</span>
                </a></li>
            }
        })
        .collect_view();
    let queue = jobs
        .iter()
        .filter(|_| show_jobs)
        .map(|(id, filename, rows)| {
            let current = *id == selected;
            view! {
                <li><a class=item_class href=format!("/?{prefix}item={id}") aria-current=current.then_some("true")
                    class=("!bg-danger-tint", move || current && failed()) on:click=move |_| fix.clear()>
                    <b class="font-medium">{format!("Import · {filename}")}</b>
                    <span class="text-sm text-ink-2">{format!("{rows} {} to fix", plural(*rows))}</span>
                    {move || (current && failed()).then(|| view! { <span class="chip danger mt-1.5 justify-self-start">"Save failed"</span> })}
                </a></li>
            }
        })
        .collect_view();
    let leave_queue = leave
        .iter()
        .filter(|_| show_leave)
        .map(|r| {
            let current = r.id == selected;
            let (title, sub) = if let Some(a) = r.approver.as_ref().filter(|_| r.approver_disabled) {
                (format!("{a}'s login is disabled"), format!("{}'s {} leave request came to you · {}", r.who, r.kind.to_lowercase(), r.dates))
            } else if r.approver.is_none() {
                (format!("{} has no manager", r.who), format!("Their {} leave request came to you · {}", r.kind.to_lowercase(), r.dates))
            } else {
                (format!("{} wants {} off", r.who, r.dates), format!("{} leave · {}", r.kind, crate::decide_leave::working(r.days, &r.number_format)))
            };
            let clash = r.overlap.first().map(|(who, ..)| {
                let first = who.split(' ').next().unwrap_or_default().to_owned();
                view! { <span class="chip pending mt-1.5 justify-self-start">{format!("Overlaps {first}")}</span> }
            });
            view! {
                <li><a class=item_class href=format!("/?{prefix}item={}", r.id) aria-current=current.then_some("true")
                    class=("!bg-danger-tint", move || current && failed()) on:click=move |_| decide_leave.clear()>
                    <b class="font-medium">{title}</b>
                    <span class="text-sm text-ink-2">{sub}</span>
                    {clash}
                    {move || (current && failed()).then(|| view! { <span class="chip danger mt-1.5 justify-self-start">"Couldn't decide"</span> })}
                </a></li>
            }
        })
        .collect_view();
    let (blocking_leave, own_leave) = if hr {
        (Some(leave_queue), None)
    } else {
        (None, Some(leave_queue))
    };
    let approval_queue = approvals
        .iter()
        .filter(|_| show_changes)
        .map(|a| {
            if let Some(kind) = a.file.is_some().then(|| a.label.to_lowercase()) {
                return view! {
                    <li><a class=item_class href=format!("/inbox/requests/{}", a.id)>
                        <b class="font-medium">{format!("{} sent a {kind}", a.who)}</b>
                        <span class="text-sm text-ink-2">{format!("Check it against the file · sent {}", a.sent)}</span>
                    </a></li>
                }
                .into_any();
            }
            if a.count > 1 {
                return view! {
                    <li><a class=item_class href=format!("/inbox/requests/{}", a.id)>
                        <b class="font-medium">{format!("{} sent {} changes", a.who, a.count)}</b>
                        <span class="text-sm text-ink-2">{format!("Review each one · sent {}", a.sent)}</span>
                    </a></li>
                }
                .into_any();
            }
            let current = a.id == selected;
            let sub = format!("{} → {}", a.was.as_deref().unwrap_or("not set"), a.new.as_deref().unwrap_or("not set"));
            view! {
                <li><a class=item_class href=format!("/?{prefix}item={}", a.id) aria-current=current.then_some("true")
                    class=("!bg-danger-tint", move || current && failed()) on:click=move |_| decide.clear()>
                    <b class="font-medium">{format!("{} changed {}", a.who, a.label.to_lowercase())}</b>
                    <span class="text-sm text-ink-2">{sub}</span>
                    {move || (current && failed()).then(|| view! { <span class="chip danger mt-1.5 justify-self-start">"Couldn't decide"</span> })}
                </a></li>
            }
            .into_any()
        })
        .collect_view();
    let expiry_queue = expiring
        .iter()
        .filter(|_| show_reminders)
        .map(|d| {
            let current = d.id == selected;
            view! {
                <li><a class=item_class href=format!("/?{prefix}item={}", d.id) aria-current=current.then_some("true")>
                    <b class="font-medium">{format!("{}'s {} expires", d.who, lower(&d.kind))}</b>
                    <span class="text-sm text-ink-2">{format!("{} · {}", d.on, in_days(d.days_left))}</span>
                </a></li>
            }
        })
        .collect_view();
    let reminder_queue = deletions
        .iter()
        .filter(|_| show_reminders)
        .map(|d| {
            let current = d.id == selected;
            view! {
                <li><a class=item_class href=format!("/?{prefix}item={}", d.id) aria-current=current.then_some("true")>
                    <b class="font-medium">{format!("{}'s record will be deleted", d.who)}</b>
                    <span class="text-sm text-ink-2">{format!("Retention period ends {} · {}", d.on, in_days(d.days_left))}</span>
                </a></li>
            }
        })
        .collect_view();
    let pane = match jobs.iter().find(|j| j.0 == selected) {
        Some(job) => {
            let cards = rows
                .into_iter()
                .filter(|r| r.job == selected)
                .map(|r| view! { <RowCard r fix/> })
                .collect_view();
            view! {
                <div>
                    <h2 id="pane-h" class="text-xl font-semibold text-ink">{format!("Import · {}", job.1)}</h2>
                    <p class="mt-1 text-ink-2">"These rows didn't import. Fix each one here: when it passes, the person is added."</p>
                </div>
                <Alert message=Signal::derive(move || failure(fix.value().get()))/>
                {cards}
            }
            .into_any()
        }
        // nothing to decide here, only a Pay period to export
        None if selected.is_empty() && show_due && !due.is_empty() => due
            .first()
            .map(|d| {
                let (title, when) = due_text(d);
                view! {
                    <div class="grid justify-items-start gap-3">
                        <h2 id="pane-h" class="text-xl font-semibold text-ink">{title}</h2>
                        <p class="text-ink-2">{when}</p>
                        <a class="btn pri" href=format!("/payroll?m={}", d.month)>"Open readiness check"</a>
                    </div>
                }
            })
            .into_any(),
        None => match leave.into_iter().find(|r| r.id == selected) {
            Some(r) => view! { <LeavePane r decide=decide_leave/> }.into_any(),
            None => match approvals.into_iter().find(|a| a.id == selected) {
                Some(a) => view! { <ApprovalPane a decide/> }.into_any(),
                None => match expiring.into_iter().find(|d| d.id == selected) {
                    Some(d) => view! { <ExpiringPane d/> }.into_any(),
                    None => deletions
                        .into_iter()
                        .find(|d| d.id == selected)
                        .map(|d| view! { <DeletionPane d/> })
                        .into_any(),
                },
            },
        },
    };
    view! {
        <div class="-m-6 grid min-[900px]:grid-cols-[300px_minmax(0,1fr)] min-[1100px]:grid-cols-[340px_minmax(0,1fr)] min-[1280px]:grid-cols-[400px_minmax(0,1fr)]">
            <section class="border-line bg-surface min-[900px]:border-r" aria-label="Items that need you">
                <div class="border-b border-line px-5 pt-5 pb-3">
                    <h1 class="text-xl font-semibold text-ink">"Inbox"</h1>
                    <p class="mt-1 mb-3 text-ink-2">{summary}</p>
                    <div class="flex flex-wrap gap-1.5" role="group" aria-label="Filter by type">{chips}</div>
                </div>
                {(show_due && pinned > 0).then(|| view! {
                    <h2 class="px-5 pt-4 pb-1.5 text-xs font-semibold text-ink-3">{KINDS[0].2}</h2>
                    <ul>{due_queue}</ul>
                })}
                {((show_jobs && imports > 0) || (hr && show_leave && leaves > 0)).then(|| view! {
                    <h2 class="px-5 pt-4 pb-1.5 text-xs font-semibold text-ink-3">{KINDS[1].2}</h2>
                    <ul>{queue}{blocking_leave}</ul>
                })}
                {(!hr && show_leave && leaves > 0).then(|| view! {
                    <h2 class="px-5 pt-4 pb-1.5 text-xs font-semibold text-ink-3">{KINDS[2].2}</h2>
                    <ul>{own_leave}</ul>
                })}
                {(show_changes && changes > 0).then(|| view! {
                    <h2 class="px-5 pt-4 pb-1.5 text-xs font-semibold text-ink-3">{KINDS[3].2}</h2>
                    <ul>{approval_queue}</ul>
                })}
                {(show_reminders && reminders > 0).then(|| view! {
                    <h2 class="px-5 pt-4 pb-1.5 text-xs font-semibold text-ink-3">{KINDS[4].2}</h2>
                    <ul>{expiry_queue}{reminder_queue}</ul>
                })}
                {(!setup_done && kind.is_none()).then(|| view! {
                    <ul><li><a class=item_class href="/?item=setup">
                        <b class="font-medium">"Setup checklist"</b>
                        <span class="text-sm text-ink-2">"Your company's first steps"</span>
                    </a></li></ul>
                })}
            </section>
            <section class="grid content-start gap-4 p-6" aria-labelledby="pane-h">{pane}</section>
        </div>
    }
}

/// S7's pane for one proposed change: before → after, who sent it and the last change to the
/// record, then Approve and Decline with a note. Each button is its own form, so it works
/// without JavaScript.
#[component]
fn ApprovalPane(a: Approval, decide: ServerAction<DecideChange>) -> impl IntoView {
    let pending = move || decide.pending().get();
    let form = |verdict: &'static str, id: String| {
        view! {
            <input type="hidden" name="item" value=id/>
            <input type="hidden" name="verdict" value=verdict/>
        }
    };
    let approve_id = a.id.clone();
    let anyway = a.conflict.is_some();
    let callout = a.conflict.clone().map(|(who, now)| {
        view! {
            <div class="mx-6 mb-4 grid gap-1 rounded-md border border-danger-line bg-danger-tint px-4 py-3 text-sm text-danger">
                <p class="font-semibold text-ink">{format!("{who} changed this after {} sent it.", a.first)}</p>
                <p>{format!("On the record now: {now}")}</p>
                <p>{format!("If you approve anyway, {}'s replaces it, and both stay in the history.", a.first)}</p>
            </div>
        }
    });
    let was = a.was.unwrap_or_else(|| "not set".into());
    let new = if a.sensitive {
        view! { <RevealNew item=a.id.clone() label=a.label.clone() masked=a.new/> }.into_any()
    } else {
        a.new.unwrap_or_else(|| "not set".into()).into_any()
    };
    view! {
        <article class="max-w-190 rounded-lg border border-line bg-surface" aria-labelledby="pane-h">
            <div class="border-b border-line px-6 py-4">
                <h2 id="pane-h" class="text-xl font-semibold text-ink">{format!("{} · {}", a.who, a.label)}</h2>
                <p class="mt-1 text-ink-2">
                    {(!a.title.is_empty()).then(|| format!("{} · ", a.title))}{format!("sent {}", a.sent)}
                    " · "<a class="font-medium underline" href=format!("/people/{}", a.employee)>"Open profile"</a>
                </p>
            </div>
            <dl class="grid gap-3 px-6 py-4">
                <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]">
                    <dt class="text-ink-2">{a.label.clone()}</dt>
                    <dd class="grid gap-0.5 font-medium text-ink">
                        <span><s class="font-normal text-ink-3">{was}</s>" "<span aria-label="changed to">"→"</span>" "{new}</span>
                        <span class="text-sm font-normal text-ink-2">{format!("Changed by {} from their phone", a.first)}</span>
                    </dd>
                </div>
                {(!a.last.is_empty()).then(|| view! {
                    <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]">
                        <dt class="text-ink-2">"Last change"</dt><dd>{a.last.clone()}</dd>
                    </div>
                })}
            </dl>
            {callout}
            <Alert message=Signal::derive(move || failure(decide.value().get()))/>
            <div class="flex flex-wrap items-start gap-2 border-t border-line px-6 py-4">
                <ActionForm action=decide attr:novalidate=true>
                    {form("approve", approve_id)}
                    {anyway.then(|| view! { <input type="hidden" name="anyway" value="on"/> })}
                    <button type="submit" class="btn pri" disabled=pending aria-busy=move || pending().to_string()>
                        {if anyway { "Approve anyway" } else { "Approve" }}
                    </button>
                </ActionForm>
                <ActionForm action=decide attr:novalidate=true attr:class="grid gap-2">
                    {form("decline", a.id)}
                    <details class="grid gap-2">
                        <summary class="btn cursor-pointer">"Decline…"</summary>
                        <label class=LABEL>
                            {format!("Note for {}, who will see it", a.first)}
                            <textarea class=INPUT name="note" rows="3"></textarea>
                        </label>
                        <button type="submit" class="btn justify-self-start" disabled=pending>"Decline"</button>
                    </details>
                </ActionForm>
            </div>
        </article>
    }
}

/// S7's pane for an Employee about to be Purged: what goes, what stays, and a last copy. Nothing
/// to decide: the notice leaves with the record.
#[component]
fn DeletionPane(d: Deletion) -> impl IntoView {
    let row = |label: &'static str, text: &'static str| {
        view! {
            <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]">
                <dt class="text-ink-2">{label}</dt>
                <dd>{text}</dd>
            </div>
        }
    };
    view! {
        <article class="max-w-190 rounded-lg border border-line bg-surface" aria-labelledby="pane-h">
            <div class="border-b border-line px-6 py-4">
                <h2 id="pane-h" class="text-xl font-semibold text-ink">{format!("{} · Scheduled deletion", d.who)}</h2>
                <p class="mt-1 text-ink-2">
                    {format!("Left {} · retention period ends {}, {}", d.left, d.on, in_days(d.days_left))}
                    " · "<a class="font-medium underline" href=format!("/people/{}", d.id)>"Open profile"</a>
                </p>
            </div>
            <dl class="grid gap-3 px-6 py-4">
                {row("What's deleted", "Their profile, pay, documents, leave, history and login. This can't be undone.")}
                {row("What stays", "Past payroll exports, until they are older than your retention period. Their name on changes they made to other records.")}
            </dl>
            <div class="flex flex-wrap items-center gap-3 border-t border-line px-6 py-4">
                <a class="btn" href=format!("/people/{}/data.zip", d.id) download>"Download their data"</a>
                <p class="text-sm text-ink-2">"Download it first if you need a copy."</p>
            </div>
        </article>
    }
}

/// S7's pane for a Document about to expire: which file, when, and the way to S9's Documents.
#[component]
fn ExpiringPane(d: Expiring) -> impl IntoView {
    view! {
        <article class="max-w-190 rounded-lg border border-line bg-surface" aria-labelledby="pane-h">
            <div class="border-b border-line px-6 py-4">
                <h2 id="pane-h" class="text-xl font-semibold text-ink">{format!("{} · {}", d.who, d.kind)}</h2>
                <p class="mt-1 text-ink-2">{format!("Expires {}, {}", d.on, in_days(d.days_left))}</p>
            </div>
            <dl class="grid gap-3 px-6 py-4">
                <div class="grid gap-1 sm:grid-cols-[160px_minmax(0,1fr)]">
                    <dt class="text-ink-2">"Current file"</dt>
                    <dd class="break-words">{d.filename}</dd>
                </div>
            </dl>
            <div class="flex flex-wrap items-center gap-3 border-t border-line px-6 py-4">
                <a class="btn" href=format!("/people/{}#documents-h", d.employee_id)>"Open their documents"</a>
                <p class="text-sm text-ink-2">"Upload the renewal there. This reminder goes once the expiry date has passed."</p>
            </div>
        </article>
    }
}

/// A Document kind inside a sentence: "Work permit" as "work permit", "ID card" kept.
fn lower(kind: &str) -> String {
    let mut c = kind.chars();
    match (c.next(), c.next()) {
        (Some(a), Some(b)) if b.is_lowercase() => a
            .to_lowercase()
            .chain(kind[a.len_utf8()..].chars())
            .collect(),
        _ => kind.to_owned(),
    }
}

/// "in 12 days", as a reminder counts down; "today" until the hourly job has run.
fn in_days(n: i32) -> String {
    match n {
        ..=0 => "today".to_owned(),
        1 => "tomorrow".to_owned(),
        n => format!("in {n} days"),
    }
}

/// A pinned Pay period's name and when it closes, as S7 says them.
fn due_text(d: &Due) -> (String, String) {
    let month = crate::payroll::month_title(&d.month);
    let month = month.split(' ').next().unwrap_or_default();
    let when = match d.days_left {
        ..0 => format!("Period closed {}", d.ends),
        0 => "Period closes today".to_owned(),
        1 => "Period closes tomorrow".to_owned(),
        n => format!("Period closes {} · in {n} days", d.ends),
    };
    (format!("Payroll export · {month}"), when)
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "row" } else { "rows" }
}

/// S7's empty state, once setup is done and nothing needs HR, or a Manager.
// shortcut: "Coming up" lists the next payroll and leavers' last days; expiring documents arrive with their reminders (#207)
#[component]
fn UpToDate(
    hr: bool,
    next: Option<(String, String)>,
    leavers: Vec<(String, String, String)>,
) -> impl IntoView {
    let any = next.is_some() || !leavers.is_empty();
    let payroll = next.map(|(month, on)| {
        let title = crate::payroll::month_title(&month);
        let month = title.split(' ').next().unwrap_or_default();
        view! {
            <li class="grid px-4 py-3">
                <span class="font-medium text-ink">{format!("Payroll export · {month}")}</span>
                <span class="text-sm text-ink-2">{format!("Opens here on {on}, 5 days before the period closes")}</span>
            </li>
        }
    });
    let leaving = leavers
        .into_iter()
        .map(|(id, name, day)| view! {
            <li class="grid px-4 py-3">
                <a class="font-medium text-ink underline" href=format!("/people/{id}")>{name}</a>
                <span class="text-sm text-ink-2">{format!("Last day {day}")}</span>
            </li>
        })
        .collect_view();
    let coming = any.then(|| view! {
        <ul class="mt-4 grid w-full divide-y divide-line-2 rounded-lg border border-line bg-surface text-left" aria-label="Coming up">
            {payroll}
            {leaving}
        </ul>
    });
    let says = if hr {
        "Nothing needs you right now. New requests, profile changes and reminders will show up here."
    } else {
        "No leave requests from your team. New ones show up here, with who else is off."
    };
    view! {
        <div class="grid min-h-[60vh] place-items-center text-center">
            <div class="grid max-w-[420px] justify-items-center gap-2">
                <h1 class="text-xl font-semibold text-ink">"You're up to date"</h1>
                <p class="text-ink-2">{says}</p>
                {coming}
            </div>
        </div>
    }
}

/// One row to fix: its problems and an input for each matched field.
#[component]
fn RowCard(r: RowToFix, fix: ServerAction<FixImportRow>) -> impl IntoView {
    let heading = format!("row-{}-h", r.row);
    let label_id = heading.clone();
    let title = if r.who.is_empty() {
        format!("Row {}", r.row)
    } else {
        format!("Row {} · {}", r.row, r.who)
    };
    let inputs = r
        .fields
        .into_iter()
        .map(|(key, label, value, problem)| {
            let hint = format!("row-{}-{key}", r.row);
            let bad = !problem.is_empty();
            view! {
                <label class=LABEL>
                    {label}
                    <input class=INPUT type="text" name=format!("values[{key}]") value=value
                        placeholder=(key == "pay" && !bad).then_some("Hidden. Leave blank to keep it")
                        aria-invalid=bad.then_some("true") aria-describedby=bad.then(|| hint.clone())/>
                    {bad.then(|| view! { <span id=hint class="text-xs font-medium text-pending">{problem}</span> })}
                </label>
            }
        })
        .collect_view();
    view! {
        <section class="max-w-190 rounded-lg border border-line bg-surface" aria-labelledby=label_id>
            <h3 id=heading class="border-b border-line px-6 py-4 text-lg font-semibold text-ink">{title}</h3>
            <ActionForm action=fix attr:class="grid gap-4 px-6 py-4" attr:novalidate=true>
                <input type="hidden" name="job" value=r.job/>
                <input type="hidden" name="row" value=r.row/>
                {(!r.other.is_empty()).then(|| view! {
                    <ul class="text-sm font-medium text-pending">{r.other.into_iter().map(|m| view! { <li>{m}</li> }).collect_view()}</ul>
                })}
                <div class="grid gap-4 sm:grid-cols-2">{inputs}</div>
                <button type="submit" class="btn pri justify-self-start" disabled=move || fix.pending().get()
                    aria-busy=move || fix.pending().get().to_string()>"Save and add"</button>
            </ActionForm>
        </section>
    }
}

/// The Pay periods to export, the import rows, the leave and the proposed changes, as loaded.
pub type Queue = (
    Result<Pinned, ServerFnError>,
    Result<Vec<RowToFix>, ServerFnError>,
    Result<Vec<Request>, ServerFnError>,
    Result<Vec<Approval>, ServerFnError>,
);

/// HR's or a Manager's home: the inbox when something needs them; with nothing, HR's checklist
/// until setup is done (and at `?item=setup`), then "You're up to date". A decision's result,
/// with Undo for a change, sits above.
pub fn home(
    rows: Option<Queue>,
    fix: ServerAction<FixImportRow>,
    decide: ServerAction<DecideChange>,
    decide_leave: ServerAction<DecideLeave>,
    checklist: AnyView,
    setup_done: bool,
    hr: bool,
) -> AnyView {
    let done = move || {
        fix.value().get().and_then(Result::ok).map(|added| match added {
            Some((id, who)) => view! {
                <p role="status" class="mb-6 max-w-190 rounded-sm bg-ok-tint px-3 py-2 text-sm text-ok">
                    {format!("{who} is added. ")}<a class="font-medium underline" href=format!("/people/{id}")>"Open profile"</a>
                </p>
            }.into_any(),
            None => view! {
                <p role="status" class="mb-6 max-w-190 rounded-sm bg-pending-tint px-3 py-2 text-sm text-pending">
                    "Saved. That row still has problems, shown with it."
                </p>
            }.into_any(),
        })
    };
    // the toast outlives the item that left the queue; Undo is one more decision
    let toast = move || {
        decide.value().get().and_then(Result::ok).map(|(item, text, undoable)| view! {
            <div role="status" class="fixed bottom-6 left-1/2 z-20 flex -translate-x-1/2 items-center gap-4 rounded-md bg-ink px-4 py-3 text-sm text-surface">
                <span>{text}</span>
                {undoable.then(|| view! {
                    <ActionForm action=decide>
                        <input type="hidden" name="item" value=item/>
                        <input type="hidden" name="verdict" value="undo"/>
                        <button type="submit" class="font-medium underline" disabled=move || decide.pending().get()>"Undo"</button>
                    </ActionForm>
                })}
            </div>
        })
    };
    let leave_toast = move || {
        decide_leave.value().get().and_then(Result::ok).map(|text| view! {
            <div role="status" class="fixed bottom-6 left-1/2 z-20 -translate-x-1/2 rounded-md bg-ink px-4 py-3 text-sm text-surface">{text}</div>
        })
    };
    // tracked, so picking a queue item re-renders the page
    let (item, kind) = {
        let q = use_query_map().read();
        (q.get("item"), q.get("type"))
    };
    let setup = item.as_deref() == Some("setup");
    // the result sits above the view, so it outlives the last row leaving the inbox
    let page = match rows {
        Some((Ok(Pinned { due, deletions, expiring, .. }), Ok(rows), Ok(leave), Ok(approvals)))
            if !(due.is_empty()
                && rows.is_empty()
                && leave.is_empty()
                && approvals.is_empty()
                && deletions.is_empty()
                && expiring.is_empty())
                && !setup =>
        {
            view! { <Inbox due rows leave approvals expiring deletions item kind setup_done hr fix decide decide_leave/> }
                .into_any()
        }
        Some((Ok(payroll), Ok(_), Ok(_), Ok(_))) if setup_done && !setup => {
            view! { <UpToDate hr next=payroll.next leavers=payroll.leavers/> }.into_any()
        }
        Some((Err(e), ..) | (_, Err(e), ..) | (_, _, Err(e), _) | (.., Err(e))) if !setup => {
            let m = failure(Some(Err::<(), _>(e))).unwrap_or_else(|| INTERNAL.into());
            // the rows come from HR's home page, so Retry reloads it
            view! { <crate::Failed message=m retry=|_| { _ = window().location().reload(); }/> {checklist} }.into_any()
        }
        _ => checklist,
    };
    view! { {done} {page} {toast} {leave_toast} }.into_any()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_document_kind_reads_lower_case_in_a_sentence_unless_it_starts_with_an_acronym() {
        let got = ["Work permit", "Visa", "ID card", "X", "Été"].map(super::lower);
        assert_eq!(got, ["work permit", "visa", "ID card", "X", "été"]);
    }
}
