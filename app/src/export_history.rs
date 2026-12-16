//! S18 Export history (#192, TRD §7): past Exports, whether their data changed since, and
//! Download again from the saved rows. Also what S16 compares a Pay period with.

use crate::payroll::{Change, groups, month_title};
use crate::{Failed, INTERNAL, Skeleton, failure, hr_page, signed_in};
use leptos::prelude::*;
use leptos_meta::Title;
use serde::{Deserialize, Serialize};

/// One line of S18.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportRow {
    pub id: String,
    /// The Pay period, `YYYY-MM`.
    pub month: String,
    pub by: String,
    /// The day it was made, in the Company's date format.
    pub on: String,
    pub rows: i32,
    /// The newest Export of its Pay period; older ones were replaced.
    pub latest: bool,
    /// Changes in the Pay period's data since this Export; None when it can't be compared.
    pub changes: Option<usize>,
}

/// S18's lines, newest first.
#[server]
pub async fn payroll_exports() -> Result<Vec<ExportRow>, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| store::exports(c, &user).await)
        .await
        .map_err(|e| crate::internal("payroll exports", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Only an HR admin can see payroll."))
}

const CARD: &str = "grid content-start gap-2 rounded-lg border border-line bg-surface p-4";

/// S18 at `/payroll/exports`.
#[component]
pub fn PayrollExports() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let data = Resource::new(|| (), |_| payroll_exports());
    view! {
        <Title text="Export history — HRMS"/>
        <Transition fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match data.await {
                    Ok(rows) => list(rows).into_any(),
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

fn list(rows: Vec<ExportRow>) -> impl IntoView {
    let head = view! {
        <h1 class="text-xl font-semibold text-ink">"Export history"</h1>
        <a class="btn w-fit max-md:min-h-11" href="/payroll">"Payroll"</a>
    };
    if rows.is_empty() {
        return view! {
            {head}
            <div class="grid justify-items-start gap-3 rounded-lg border border-line bg-surface p-6">
                <p class="text-ink-2">"No exports yet. The first one is made from Payroll."</p>
            </div>
        }
        .into_any();
    }
    let items = rows
        .into_iter()
        .map(|x| {
            let status = match (x.latest, x.changes) {
                (false, _) => "Replaced by a later Export".to_owned(),
                (true, None) => "Not compared".to_owned(),
                (true, Some(0)) => "Up to date".to_owned(),
                (true, Some(1)) => "1 change since".to_owned(),
                (true, Some(n)) => format!("{n} changes since"),
            };
            let title = month_title(&x.month);
            let changed = x.latest && x.changes.is_some_and(|n| n > 0);
            view! {
                <li class="grid gap-2 border-t border-line-2 px-4 py-3 first:border-t-0 md:grid-cols-[1fr_1fr_8rem_1fr_auto] md:items-center md:gap-4">
                    <span class="font-medium text-ink">{title.clone()}</span>
                    <span class="text-sm text-ink-2"><span class="text-ink-3 md:hidden">"By "</span>{x.by}</span>
                    <span class="text-sm text-ink-2"><span class="text-ink-3 md:hidden">"On "</span>{x.on}</span>
                    <span class="text-sm text-ink-2">{format!("{} rows · ", x.rows)}{status}</span>
                    <span class="flex flex-wrap gap-2">
                        <a class="btn max-md:min-h-11" href=format!("/payroll/exports.csv?id={}", x.id)
                            download=format!("payroll-{}.csv", x.month) aria-label=format!("Download again, {title}")>"Download again"</a>
                        {changed.then(|| view! {
                            <a class="btn max-md:min-h-11" href=format!("/payroll?m={}&view=changed", x.month)
                                aria-label=format!("View changes in {title} since the Export")>"View changes"</a>
                        })}
                    </span>
                </li>
            }
        })
        .collect_view();
    view! {
        {head}
        <section class=CARD aria-labelledby="past-h">
            <h2 id="past-h" class="sr-only">"Exports"</h2>
            <ul class="rounded-lg border border-line" aria-label="Exports">{items}</ul>
        </section>
    }
    .into_any()
}

#[cfg(feature = "ssr")]
pub use store::*;

#[cfg(feature = "ssr")]
mod store {
    use super::{Change, ExportRow, groups};
    use crate::authorize::{Action, Target, actor, authorize};
    use crate::payroll::{Baseline, FIELDS, csv, is_sensitive, store::full_rows};
    use sqlx::PgConnection;

    /// What an Export held: which field fills each column, and one row per Employee.
    pub struct Saved {
        pub sources: Vec<String>,
        pub ids: Vec<String>,
        pub rows: Vec<Vec<String>>,
    }

    pub async fn saved(c: &mut PgConnection, id: &str) -> sqlx::Result<Saved> {
        let sources: Vec<String> =
            sqlx::query_scalar("select sources from payroll_export where id = $1::uuid")
                .bind(id)
                .fetch_one(&mut *c)
                .await?;
        let rows: Vec<(Option<String>, Vec<String>)> = sqlx::query_as(
            "select x.employee_ids[r.n::int]::text, array(select jsonb_array_elements_text(r.v))
             from payroll_export x, jsonb_array_elements(x.rows) with ordinality r (v, n)
             where x.id = $1::uuid order by r.n",
        )
        .bind(id)
        .fetch_all(c)
        .await?;
        let (ids, rows) = rows
            .into_iter()
            .map(|(i, r)| (i.unwrap_or_default(), r))
            .unzip();
        Ok(Saved { sources, ids, rows })
    }

    /// The Export a Pay period starting `first` is compared with, and what it held.
    // shortcut: someone in the Export who is not in the Pay period now is not reported.
    pub async fn baseline(
        c: &mut PgConnection,
        first: &str,
    ) -> sqlx::Result<Option<(Baseline, Saved)>> {
        let head: Option<(String, String, String, bool)> = sqlx::query_as(
            "select x.id::text, to_char(x.period_start, 'YYYY-MM'),
                    (x.exported_at at time zone co.time_zone)::date::text,
                    x.period_start = $1::date
             from payroll_export x cross join company co
             where x.period_start <= $1::date and cardinality(x.employee_ids) > 0
             order by x.period_start desc, x.exported_at desc limit 1",
        )
        .bind(first)
        .fetch_optional(&mut *c)
        .await?;
        let Some((id, month, on, same_period)) = head else {
            return Ok(None);
        };
        let saved = saved(c, &id).await?;
        Ok(Some((
            Baseline {
                month,
                on,
                same_period,
            },
            saved,
        )))
    }

    /// Per current row (by Employee id): None when it isn't in `saved`, else the cells of the
    /// columns `saved` held that differ now. Pay, bank and ID values are left out.
    pub fn diff(
        saved: &Saved,
        now: &[(String, Vec<String>)],
    ) -> Vec<(String, Option<Vec<Change>>)> {
        now.iter()
            .map(|(id, cells)| {
                let changes = (|| {
                    let old = &saved.rows[saved.ids.iter().position(|i| i == id)?];
                    Some(
                        saved
                            .sources
                            .iter()
                            .enumerate()
                            .filter_map(|(j, k)| {
                                let i = FIELDS.iter().position(|f| f.0 == k)?;
                                let was = old.get(j)?;
                                (*was != cells[i]).then(|| {
                                    let shown = !is_sensitive(i);
                                    Change {
                                        field: k.clone(),
                                        old: shown.then(|| was.clone()),
                                        new: shown.then(|| cells[i].clone()),
                                    }
                                })
                            })
                            .collect(),
                    )
                })();
                (id.clone(), changes)
            })
            .collect()
    }

    /// The changes in a diff: each cell of a row that differs once, and each new row once.
    pub fn count(d: &[(String, Option<Vec<Change>>)]) -> usize {
        d.iter()
            .map(|(_, c)| c.as_ref().map_or(1, |c| groups(c).len()))
            .sum()
    }

    /// S18's lines: the newest 50 Exports. None unless `user` may export payroll.
    // shortcut: the newest 50, no paging.
    pub async fn exports(c: &mut PgConnection, user: &str) -> sqlx::Result<Option<Vec<ExportRow>>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::PayrollExport, &Target::Company).is_err() {
            return Ok(None);
        }
        let (dates, numbers): (String, String) =
            sqlx::query_as("select date_format, number_format from company")
                .fetch_one(&mut *c)
                .await?;
        let lines: Vec<(String, String, String, String, i32, bool)> = sqlx::query_as(
            "select x.id::text, to_char(x.period_start, 'YYYY-MM'),
                    coalesce(e.first_name || ' ' || e.last_name, u.email::text, 'A former user'),
                    (x.exported_at at time zone co.time_zone)::date::text,
                    jsonb_array_length(x.rows),
                    x.exported_at = max(x.exported_at) over (partition by x.period_start)
             from payroll_export x cross join company co
             left join app_user u on u.id = x.exported_by
             left join employee e on e.id = u.employee_id
             order by x.exported_at desc limit 50",
        )
        .fetch_all(&mut *c)
        .await?;
        let mut out = Vec::new();
        for (id, month, by, on, rows, latest) in lines {
            let mut changes = None;
            if latest {
                let saved = saved(c, &id).await?;
                if !saved.ids.is_empty() {
                    let now = full_rows(c, &format!("{month}-01"), &dates, &numbers).await?;
                    changes = Some(count(&diff(&saved, &now)));
                }
            }
            out.push(ExportRow {
                id,
                month,
                by,
                on: crate::format::date(&on, &dates),
                rows,
                latest,
                changes,
            });
        }
        Ok(Some(out))
    }

    /// Download again: the saved file of Export `id` as (its Pay period `YYYY-MM`, the CSV),
    /// written to the Access log before it is returned. None unless `user` may export payroll,
    /// or there is no such Export.
    pub async fn download(
        c: &mut PgConnection,
        user: &str,
        id: &str,
    ) -> sqlx::Result<Option<(String, String)>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::PayrollExport, &Target::Company).is_err() {
            return Ok(None);
        }
        let head: Option<(String, Vec<String>)> = sqlx::query_as(
            "select to_char(period_start, 'YYYY-MM'), array(select jsonb_array_elements_text(columns))
             from payroll_export where id = $1::uuid",
        )
        .bind(id)
        .fetch_optional(&mut *c)
        .await?;
        let Some((month, headers)) = head else {
            return Ok(None);
        };
        sqlx::query(
            "insert into sensitive_view (company_id, field, viewed_by, viewed_by_name)
             select u.company_id, 'payroll_export_again', u.id,
                    coalesce(e.first_name || ' ' || e.last_name, u.email::text)
             from app_user u left join employee e on e.id = u.employee_id
             where u.id = $1::uuid",
        )
        .bind(user)
        .execute(&mut *c)
        .await?;
        let rows = saved(c, id).await?.rows;
        Ok(Some((month, csv(&headers, &rows))))
    }
}
