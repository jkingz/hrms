//! S7 Inbox, HR's home (#98, TRD §11): computed on each load, nothing stored. For now its only
//! items are rows of finished imports that didn't become Employees, fixed here one at a time.
//! With nothing to fix, home is the S3 setup checklist until setup is done, then "You're up to date";
//! `?item=setup` opens the checklist from the queue. Chips and groups follow S7 (#104).
// shortcut: import rows are the only items; change requests and reminders join in M5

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

#[cfg(feature = "ssr")]
const ONLY_HR: &str = "Only HR admins can fix imported rows.";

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

/// The item count on the rail's Inbox link, for whoever may import; an error for anyone else.
#[server]
pub async fn inbox_count() -> Result<i64, ServerFnError> {
    crate::auth::in_session(async |c, user| crate::import::to_fix_count(c, &user).await)
        .await
        .map_err(|e| crate::internal("inbox count", e))?
        .flatten()
        .ok_or_else(|| ServerFnError::new(ONLY_HR))
}

/// Item types in chip order: the `?type=` value, its chip label and its queue group.
// shortcut: imports are the only type; Pinned, Approvals and Reminders join with their items (M4–M7)
const KINDS: [(&str, &str, &str); 1] = [("imports", "Imports", "Blocking")];

/// The split queue and pane: chips, then one queue item per import with rows to fix, grouped,
/// then the setup checklist while it's unfinished. `rows` is never empty.
#[component]
pub fn Inbox(
    rows: Vec<RowToFix>,
    item: Option<String>,
    kind: Option<String>,
    setup_done: bool,
    fix: ServerAction<FixImportRow>,
) -> impl IntoView {
    let mut jobs: Vec<(String, String, usize)> = vec![];
    for r in &rows {
        match jobs.iter_mut().find(|j| j.0 == r.job) {
            Some(j) => j.2 += 1,
            None => jobs.push((r.job.clone(), r.filename.clone(), 1)),
        }
    }
    // every item is an import for now, so a type filter either keeps them all or is unknown
    let kind = kind.filter(|k| KINDS.iter().any(|(t, ..)| t == k));
    let selected = jobs
        .iter()
        .find(|j| Some(&j.0) == item.as_ref())
        .unwrap_or(&jobs[0])
        .clone();
    let n = jobs.len();
    let summary = if n == 1 {
        "1 thing needs you.".to_owned()
    } else {
        format!("{n} things need you, most urgent first.")
    };
    let chip = "inline-flex min-h-7 items-center rounded-sm border border-line bg-surface px-2.5 text-sm font-medium \
        text-ink-2 aria-[current=true]:border-ink aria-[current=true]:bg-ink aria-[current=true]:text-surface";
    let chips = std::iter::once(("", "All"))
        .chain(KINDS.iter().map(|(t, label, _)| (*t, *label)))
        .map(|(t, label)| {
            let href = if t.is_empty() { "/".to_owned() } else { format!("/?type={t}") };
            let current = kind.as_deref().unwrap_or("") == t;
            view! { <a class=chip href=href aria-current=current.then_some("true")>{format!("{label} {n}")}</a> }
        })
        .collect_view();
    let prefix = kind
        .as_ref()
        .map_or(String::new(), |k| format!("type={k}&"));
    let failed = move || matches!(fix.value().get(), Some(Err(_)));
    let item_class = "grid w-full gap-0.5 border-t border-line-2 px-5 py-3 hover:bg-surface-hover \
        aria-[current=true]:bg-action-tint aria-[current=true]:shadow-[inset_0_0_0_1.5px_var(--color-action)]";
    let queue = jobs
        .iter()
        .map(|(id, filename, rows)| {
            let current = *id == selected.0;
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
    let cards = rows
        .into_iter()
        .filter(|r| r.job == selected.0)
        .map(|r| view! { <RowCard r fix/> })
        .collect_view();
    view! {
        <div class="-m-6 grid min-[900px]:grid-cols-[300px_minmax(0,1fr)] min-[1100px]:grid-cols-[340px_minmax(0,1fr)] min-[1280px]:grid-cols-[400px_minmax(0,1fr)]">
            <section class="border-line bg-surface min-[900px]:border-r" aria-label="Items that need you">
                <div class="border-b border-line px-5 pt-5 pb-3">
                    <h1 class="text-xl font-semibold text-ink">"Inbox"</h1>
                    <p class="mt-1 mb-3 text-ink-2">{summary}</p>
                    <div class="flex flex-wrap gap-1.5" role="group" aria-label="Filter by type">{chips}</div>
                </div>
                <h2 class="px-5 pt-4 pb-1.5 text-xs font-semibold text-ink-3">{KINDS[0].2}</h2>
                <ul>{queue}</ul>
                {(!setup_done && kind.is_none()).then(|| view! {
                    <ul><li><a class=item_class href="/?item=setup">
                        <b class="font-medium">"Setup checklist"</b>
                        <span class="text-sm text-ink-2">"Your company's first steps"</span>
                    </a></li></ul>
                })}
            </section>
            <section class="grid content-start gap-4 p-6" aria-labelledby="pane-h">
                <div>
                    <h2 id="pane-h" class="text-xl font-semibold text-ink">{format!("Import · {}", selected.1)}</h2>
                    <p class="mt-1 text-ink-2">"These rows didn't import. Fix each one here: when it passes, the person is added."</p>
                </div>
                <Alert message=Signal::derive(move || failure(fix.value().get()))/>
                {cards}
            </section>
        </div>
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "row" } else { "rows" }
}

/// S7's empty state, once setup is done and nothing needs HR.
// shortcut: "Coming up" lists nothing yet: leavers' last days arrive with offboarding (S13), the payroll export in M6, expiring documents in M7
#[component]
fn UpToDate() -> impl IntoView {
    view! {
        <div class="grid min-h-[60vh] place-items-center text-center">
            <div class="grid max-w-[420px] justify-items-center gap-2">
                <h1 class="text-xl font-semibold text-ink">"You're up to date"</h1>
                <p class="text-ink-2">"Nothing needs you right now. New requests, profile changes and reminders will show up here."</p>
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

/// HR home: the inbox when something needs HR; with nothing, the checklist until setup is done
/// (and at `?item=setup`), then "You're up to date".
pub fn home(
    rows: Option<Result<Vec<RowToFix>, ServerFnError>>,
    fix: ServerAction<FixImportRow>,
    checklist: AnyView,
    setup_done: bool,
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
    // tracked, so picking a queue item re-renders the page
    let (item, kind) = {
        let q = use_query_map().read();
        (q.get("item"), q.get("type"))
    };
    let setup = item.as_deref() == Some("setup");
    // the result sits above the view, so it outlives the last row leaving the inbox
    let page = match rows {
        Some(Ok(rows)) if !rows.is_empty() && !setup => {
            view! { <Inbox rows item kind setup_done fix/> }.into_any()
        }
        Some(Ok(_)) if setup_done && !setup => view! { <UpToDate/> }.into_any(),
        Some(Err(e)) if !setup => {
            let m = failure(Some(Err::<(), _>(e))).unwrap_or_else(|| INTERNAL.into());
            view! { <Alert message=Signal::stored(Some(m))/> {checklist} }.into_any()
        }
        _ => checklist,
    };
    view! { {done} {page} }.into_any()
}
