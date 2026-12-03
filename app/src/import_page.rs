//! S5 CSV import (#95): the page at `/people/import`. Upload, Match columns and Review rows are
//! plain forms posted to `/api/import…` routes, which come back here with `?job=` (and `?tab=`,
//! or `?problem=` when they refuse). The rules are in `import.rs`.

use crate::{Alert, INTERNAL, LABEL, SELECT, Skeleton, failure, signed_in, signed_in_page};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, Serialize};

/// One row that won't import: its number in the file, who it is, and each problem as (field, message).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Problem {
    pub row: i32,
    pub who: String,
    pub messages: Vec<(String, String)>,
}

/// A job as S5 shows it. `columns` are (name in the file, an example value, field key or "").
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JobView {
    pub id: String,
    pub filename: String,
    pub imported: bool,
    pub total: usize,
    pub ready: usize,
    pub more: usize,
    pub columns: Vec<(String, String, String)>,
    pub fields: Vec<(String, String)>,
    pub problems: Vec<Problem>,
}

#[cfg(feature = "ssr")]
const ONLY_HR: &str = "Only HR admins can import people.";

/// A job to show, for whoever may import (`Import`); None when there is no such job.
#[server]
pub async fn import_job(job: String) -> Result<Option<JobView>, ServerFnError> {
    use crate::{auth, import};
    auth::in_session(async |c, user| import::view(c, &user, &job).await)
        .await
        .map_err(|e| crate::internal("import job", e))?
        .map_or_else(|| Err(ServerFnError::new(ONLY_HR)), Ok)
}

fn problem_text(p: &str) -> &'static str {
    match p {
        "size" => "Upload a file of up to 2 MB.",
        "type" => {
            "That isn't a CSV file. In your spreadsheet app, choose Save as or Download, then CSV, and upload that. Nothing was imported."
        }
        "csv" => {
            "That file has a quote that never closes, so it can't be read. Fix it in your spreadsheet app and upload it again."
        }
        "empty" => "That file has no rows below its column names.",
        "rows" => "Files can have up to 1,000 rows. Split it and upload each part.",
        "twice" => "Each field can match one column only.",
        "required" => {
            "Match a column to First name, Last name, Work email, Start date and Employment type."
        }
        "gone" => "That import is finished or doesn't exist. Upload the file again.",
        _ => "Choose a CSV file to upload.",
    }
}

#[component]
pub fn ImportPage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let query = use_query_map();
    let job = Resource::new(
        move || query.read().get("job"),
        |j| async move {
            match j {
                Some(j) => import_job(j).await,
                None => Ok(None),
            }
        },
    );
    view! {
        <Title text="Import people — HRMS"/>
        <Suspense fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let me = me.await;
                let page = if matches!(me, Ok(Some((_, false, _)))) {
                    view! { <p class="text-ink-2">{"Only HR admins can import people."}</p> }.into_any()
                } else {
                    match job.await {
                        Ok(Some(j)) => view! { <Job job=j/> }.into_any(),
                        Ok(None) => view! { <Upload/> }.into_any(),
                        r => {
                            let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                            view! { <Alert message=Signal::stored(Some(m))/> }.into_any()
                        }
                    }
                };
                signed_in_page(me, view! {
                    <h1 class="text-xl font-semibold text-ink">"Import people"</h1>
                    {page}
                }.into_any())
            })}
        </Suspense>
    }
}

/// The empty state: the drop zone and the template.
#[component]
fn Upload() -> impl IntoView {
    let query = use_query_map();
    let problem = query
        .read_untracked()
        .get("problem")
        .map(|p| problem_text(&p));
    let sent = crate::sending();
    view! {
        <div class=format!("mx-auto mt-8 grid max-w-160 justify-items-center gap-2 rounded-lg border-[1.5px] border-dashed p-10 text-center {}",
            if problem.is_some() { "border-danger-line bg-danger-tint" } else { "border-line-input bg-surface" })>
            <h2 class="text-lg font-semibold text-ink">"Upload your staff spreadsheet"</h2>
            {problem.map(|p| view! { <p role="alert" class="max-w-115 font-medium text-danger">{p}</p> })}
            <p class="max-w-115 text-ink-2">
                "Save it as a CSV file first, up to 2 MB and 1,000 rows. Columns are matched for you, and you check them before anything imports."
            </p>
            <form method="post" action="/api/import" enctype="multipart/form-data" class="mt-2 grid justify-items-center gap-3"
                on:submit=move |_| sent.set(true)>
                <label class=LABEL>
                    "CSV file"
                    <input class="text-md text-ink" type="file" name="file" accept=".csv,text/csv"/>
                </label>
                <div class="flex flex-wrap justify-center gap-2">
                    <button type="submit" class="btn pri" disabled=move || sent.get()>"Upload"</button>
                    <a class="btn" href="/import-template.csv" download="people-template.csv">"Download template"</a>
                </div>
            </form>
        </div>
    }
}

/// A job: its columns, its review, or once imported its result.
#[component]
fn Job(job: JobView) -> impl IntoView {
    let query = use_query_map();
    let tab = query.read_untracked().get("tab");
    let problem = query
        .read_untracked()
        .get("problem")
        .map(|p| problem_text(&p));
    let id = job.id.clone();
    let sent = crate::sending();
    let JobView {
        filename,
        imported,
        total,
        ready,
        more,
        columns,
        fields,
        problems,
        ..
    } = job;
    let fix = problems.len() + more;
    let matched = columns.iter().filter(|c| !c.2.is_empty()).count();
    let step = if imported || tab.as_deref() == Some("review") {
        2
    } else {
        1
    };
    let steps = ["Upload", "Match columns", "Review rows"];
    let list = problems
        .into_iter()
        .map(|p| {
            view! {
                <li class="grid gap-1 border-t border-line-2 py-3 first:border-0">
                    <span><span class="text-sm text-ink-3">{format!("Row {} · ", p.row)}</span><b class="font-medium">{p.who}</b></span>
                    {p.messages.into_iter().map(|(f, m)| view! { <span class="text-sm font-medium text-pending">{format!("{f}: {m}")}</span> }).collect_view()}
                </li>
            }
        })
        .collect_view();
    let rest = (more > 0).then(
        || view! { <p class="py-3 text-sm text-ink-2">{format!("and {more} more rows.")}</p> },
    );
    let body = if imported {
        view! {
            <div role="status" class="grid gap-2 py-4">
                <h2 class="text-lg font-semibold text-ink">{format!("{ready} {} imported", if ready == 1 { "person" } else { "people" })}</h2>
                <p class="text-ink-2">"Their records are in People, with \"import\" in each history."
                    {(fix > 0).then(|| format!(" {fix} {} didn't import. They wait in your inbox to fix.", if fix == 1 { "row" } else { "rows" }))}</p>
                <div class="flex gap-2"><a class="btn pri" href="/people">"Open People"</a>
                    {(fix > 0).then(|| view! { <a class="btn" href="/">"Open inbox"</a> })}
                    <a class="btn" href="/people/import">"Import another file"</a></div>
            </div>
            <ul>{list}</ul>{rest}
        }.into_any()
    } else if step == 1 {
        let n = columns.len();
        view! {
            <form method="post" action=format!("/api/import/{id}") on:submit=move |_| sent.set(true)>
                <p class="py-3 text-ink-2">{format!("{n} columns found. {matched} matched for you. Change any match below.")}</p>
                <Alert message=Signal::stored(problem.map(str::to_owned))/>
                <ul>{columns.into_iter().enumerate().map(|(i, (h, example, field))| {
                    let opts = fields.clone();
                    view! { <li class="grid gap-1 border-t border-line-2 py-3 sm:grid-cols-3 sm:gap-4">
                        <span><span class="block text-sm text-ink-3">"In your file"</span><b class="font-medium break-words">{h.clone()}</b></span>
                        <span><span class="block text-sm text-ink-3">"Example"</span><span class="break-words text-ink-2">{example}</span></span>
                        <select class=SELECT name=format!("c{i}") aria-label=format!("Field for {h}")>
                            <option value="">"Don't import"</option>
                            {opts.into_iter().map(|(k, l)| { let on = k == field; view! { <option value=k selected=on>{l}</option> } }).collect_view()}
                        </select></li> }
                }).collect_view()}</ul>
                <div class="mt-4 flex items-center justify-end gap-2 border-t border-line pt-4">
                    <a class="btn" href="/people/import">"Replace file"</a>
                    <button type="submit" class="btn pri" disabled=move || sent.get()>"Continue to review"</button>
                </div>
            </form>
        }.into_any()
    } else {
        let count = |n: usize, what: &'static str, tone: &'static str| view! { <div><b class=format!("block text-xl font-semibold {tone}")>{n}</b><span class="text-sm text-ink-3">{what}</span></div> };
        view! {
            <div class="flex gap-8 border-b border-line-2 py-4">
                {count(total, "Rows in the file", "")}{count(ready, "Will import", "")}{count(fix, "To fix", if fix > 0 { "text-pending" } else { "" })}
            </div>
            {(fix > 0).then(|| view! { <p class="mt-4 mb-1 text-sm font-medium text-ink-3">"Rows that won't import. Import the rest and fix these later from your inbox"</p> })}
            <ul>{list}</ul>{rest}
            <form method="post" action=format!("/api/import/{id}/run") class="mt-4 flex items-center justify-end gap-2 border-t border-line pt-4"
                on:submit=move |_| sent.set(true)>
                <span class="mr-auto text-sm">{format!("{fix} rows will wait in your inbox")}</span>
                <a class="btn" href=format!("/people/import?job={id}")>"Back"</a>
                <button type="submit" class="btn pri" disabled=move || ready == 0 || sent.get()>{format!("Import {ready} {}", if ready == 1 { "person" } else { "people" })}</button>
            </form>
        }.into_any()
    };
    view! {
        <article class="max-w-245 rounded-lg border border-line bg-surface">
            <div class="border-b border-line px-6 pt-5 pb-4">
                <h2 class="text-xl font-semibold text-ink">{if imported { "Import finished" } else { "Check your spreadsheet before it imports" }}</h2>
                <p class="mt-1 text-ink-2"><b class="font-medium text-ink">{filename}</b>{format!(" · {total} rows")}</p>
                <ol class="mt-4 flex flex-wrap gap-x-6 gap-y-1 text-sm" aria-label="Steps">
                    {steps.iter().enumerate().map(|(i, s)| view! {
                        <li aria-current=(i == step).then_some("step") class=if i == step { "font-semibold text-ink" } else { "text-ink-3" }>{format!("{}. {s}", i + 1)}</li>
                    }).collect_view()}
                </ol>
            </div>
            <div class="px-6 pb-5">{body}</div>
        </article>
    }
}
