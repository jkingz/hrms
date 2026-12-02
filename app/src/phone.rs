//! The Employee phone app (M4, design-system §11, `designs/phone.css`): the bottom tab bar and
//! E1 Home (#105). Complete without JavaScript.

use crate::{Alert, Destination, INTERNAL, Record, failure};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;

/// E1's data: Company, the Employee's first and last name, the greeting for the hour in the
/// Company's time zone, and the items of their own Completeness still missing.
pub type E1 = (String, String, String, String, Vec<String>);

#[cfg(feature = "ssr")]
/// Completeness items HR sets; the rest the Employee fills in themselves (GLOSSARY).
const SET_BY_HR: [&str; 4] = ["Job title", "Department", "Employment type", "Pay"];

#[cfg(feature = "ssr")]
fn greeting(hour: i32) -> &'static str {
    match hour {
        0..12 => "Good morning",
        12..18 => "Good afternoon",
        _ => "Good evening",
    }
}

/// E1 for the signed-in User's own record (`ViewPersonal`, and `RevealSensitive` because
/// Completeness checks whether bank and ID are filled in; no value is read, so nothing to log).
#[server]
pub async fn my_home() -> Result<E1, ServerFnError> {
    use crate::authorize::{Action, Target, actor, authorize};
    let r = crate::auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let own = Target::Employee {
            id: me.employee_id,
            manager_id: None,
        };
        if authorize(&me, Action::ViewPersonal, &own)
            .and(authorize(&me, Action::RevealSensitive, &own))
            .is_err()
        {
            return Ok(None);
        }
        let id = me.employee_id.to_string();
        let (company, first, last, hour): (String, String, String, i32) = sqlx::query_as(
            "select co.name, e.first_name, e.last_name,
                    extract(hour from now() at time zone co.time_zone)::int
             from employee e join company co on co.id = e.company_id where e.id = $1::uuid",
        )
        .bind(&id)
        .fetch_one(&mut *c)
        .await?;
        let mut missing = crate::employees::missing(c, &id).await?.unwrap_or_default();
        missing.retain(|m| !SET_BY_HR.contains(&m.as_str()));
        Ok(Some((
            company,
            first,
            last,
            greeting(hour).to_owned(),
            missing,
        )))
    })
    .await
    .map_err(|e| crate::internal("my home", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Sign in to see your home page."))
}

/// E3 for the signed-in User's own record, read-only: S9's `Record` with Personal, Emergency
/// contacts, Bank and ID masked (never in full, TRD §4) and Documents.
#[server]
pub async fn my_profile() -> Result<Record, ServerFnError> {
    use crate::authorize::{Action, actor, authorize};
    let r = crate::auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let id = me.employee_id.to_string();
        let Some((manager_id, mut record)) = crate::employees::profile(c, &id).await? else {
            return Ok(None);
        };
        let own = crate::employee_target(&id, manager_id)?;
        if [
            Action::ViewPersonal,
            Action::RevealSensitive,
            Action::ViewDocuments,
        ]
        .into_iter()
        .any(|a| authorize(&me, a, &own).is_err())
        {
            return Ok(None);
        }
        record.contacts = Some(crate::employees::contacts(c, &id).await?);
        record.sensitive = Some(crate::employees::sensitive(c, &id).await?);
        record.documents = crate::documents::list(c, &user, &id).await?;
        Ok(Some(record))
    })
    .await
    .map_err(|e| crate::internal("my profile", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Sign in to see your profile."))
}

/// One E3 row: label above the value, or "Missing" when there is none.
#[component]
fn Row(label: String, value: Option<String>) -> impl IntoView {
    view! {
        <div class="prow">
            <span>
                <small>{label}</small>
                {match value {
                    Some(v) => view! { <b class="break-words">{v}</b> }.into_any(),
                    None => view! { <b class="text-ink-3">"Missing"</b> }.into_any(),
                }}
            </span>
        </div>
    }
}

/// E3 My profile (#106), read-only.
// shortcut: no editing, "With HR" chips or document tasks yet; they come with #107 and #108
#[component]
pub fn Profile() -> impl IntoView {
    let me = Resource::new(|| (), |_| my_profile());
    let loading = || {
        view! {
            <main class="phone">
                <div class="psec">
                    <div class="pcard grid gap-3 p-4" aria-busy="true" aria-label="Loading">
                        <span class="sk h-4 w-40"></span><span class="sk w-60"></span><span class="sk w-45"></span>
                    </div>
                </div>
            </main>
        }
    };
    view! {
        <Title text="My profile — HRMS"/>
        <Suspense fallback=loading>
            {move || Suspend::new(async move {
                match me.await {
                    Ok(r) => {
                        let get = |f: &str| r.fields.iter().find(|(k, ..)| k == f).and_then(|(.., v)| v.clone());
                        let rows = |fs: &[(&str, &str)]| fs.iter().map(|(f, l)| view! { <Row label=l.to_string() value=get(f)/> }).collect_view();
                        let ini: String = r.name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
                        let line = [get("job_title"), get("department_id")].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                        let personal = [("phone", "Mobile phone"), ("personal_email", "Personal email"), ("address", "Home address"), ("date_of_birth", "Date of birth")];
                        let hr = [("job_title", "Job title"), ("manager_id", "Manager"), ("start_date", "Start date")];
                        let contacts = r.contacts.clone().unwrap_or_default();
                        let contacts = if contacts.is_empty() {
                            view! { <Row label="Name".into() value=None/><Row label="Phone".into() value=None/> }.into_any()
                        } else {
                            contacts.into_iter().map(|(_, name, rel, phone)| {
                                let name = if rel.is_empty() { name } else { format!("{name}, {rel}") };
                                view! { <Row label="Name".into() value=Some(name)/><Row label="Phone".into() value=Some(phone)/> }
                            }).collect_view().into_any()
                        };
                        let shown = ["bank_account_number", "national_id", "tax_id"];
                        let labels = ["Bank account", "National ID", "Tax ID"];
                        let bank = r.sensitive.clone().unwrap_or_default().into_iter()
                            .filter_map(|(f, v)| shown.iter().position(|s| *s == f).map(|i| (labels[i], v)))
                            .map(|(label, v)| match v {
                                Some(m) => {
                                    let tail = m.strip_prefix("•••• ").map(str::to_owned);
                                    let aria = tail.map_or("Hidden".into(), |t| format!("Hidden, ends in {t}"));
                                    view! {
                                        <div class="prow"><span>
                                            <small>{label}</small>
                                            <b class="tracking-[.14em] text-ink-2" role="img" aria-label=aria>{m}</b>
                                        </span></div>
                                    }.into_any()
                                }
                                None => view! { <Row label=label.into() value=None/> }.into_any(),
                            }).collect_view();
                        let docs = r.documents.clone().unwrap_or_default();
                        let docs = if docs.is_empty() {
                            view! { <p class="p-4 text-sm text-ink-2">"No documents yet."</p> }.into_any()
                        } else {
                            docs.into_iter().map(|d| {
                                let v = d.expires.map_or(d.filename, |e| format!("Expires {e}"));
                                view! { <Row label=d.kind value=Some(v)/> }
                            }).collect_view().into_any()
                        };
                        view! {
                            <main class="phone">
                                <h1 class="px-5 pt-3 text-lg font-semibold">"My profile"</h1>
                                <div class="flex items-center gap-3 px-5 pt-2">
                                    <span class="av size-14 rounded-lg text-lg" aria-hidden="true">{ini}</span>
                                    <div>
                                        <h2 class="text-xl font-semibold">{r.name.clone()}</h2>
                                        <p class="text-sm text-ink-2">{line}</p>
                                    </div>
                                </div>
                                <section class="psec"><h2>"Personal"</h2><div class="pcard">{rows(&personal)}</div></section>
                                <section class="psec"><h2>"Emergency contact"</h2><div class="pcard">{contacts}</div></section>
                                <section class="psec">
                                    <h2>"Bank and ID"</h2>
                                    <div class="pcard">{bank}</div>
                                    <p class="mt-2 text-xs text-ink-3">"Only you and HR can see this."</p>
                                </section>
                                <section class="psec"><h2>"Documents"</h2><div class="pcard">{docs}</div></section>
                                <section class="psec pb-6"><h2>"Set by HR"</h2><div class="pcard">{rows(&hr)}</div></section>
                            </main>
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="phone p-5"><Alert message=Signal::stored(Some(m))/></main> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

/// The phone's bottom tab bar, in place of the rail below 768px.
// shortcut: no unread dot on Notifications yet; it comes with E5 (#113)
#[component]
pub fn TabBar(links: &'static [Destination]) -> impl IntoView {
    view! {
        <div class="tabbar md:hidden">
            <nav aria-label="Main">
                {links.iter().map(|&(label, href, icon)| view! {
                    <A href=href exact=true>
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
                            aria-hidden="true" inner_html=icon></svg>
                        {label}
                    </A>
                }).collect_view()}
            </nav>
        </div>
    }
}

/// E1 Employee home: their one task, or "Nothing to do".
// shortcut: leave balances, "Request leave" and "Coming up" are M5; "Waiting on someone else"
// comes with the changes tray (#107), the first thing that makes a pending change
#[component]
pub fn Home() -> impl IntoView {
    let home = Resource::new(|| (), |_| my_home());
    let loading = || {
        view! {
            <main class="phone">
                <div class="psec">
                    <div class="pcard grid gap-3 p-4" aria-busy="true" aria-label="Loading">
                        <span class="sk h-4 w-40"></span><span class="sk w-60"></span><span class="sk w-45"></span>
                    </div>
                </div>
            </main>
        }
    };
    view! {
        <Title text="Home — HRMS"/>
        <Suspense fallback=loading>
            {move || Suspend::new(async move {
                match home.await {
                    Ok((company, first, last, hello, missing)) => {
                        let ini = |s: &str| s.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>();
                        let task = if missing.is_empty() {
                            view! {
                                <div class="pcard p-4">
                                    <b class="font-semibold">"Nothing to do"</b>
                                    <p class="mt-0.5 text-sm text-ink-2">"Your details are complete. HR will ask here if they need anything."</p>
                                </div>
                            }.into_any()
                        } else {
                            view! {
                                <div class="task">
                                    <b>"Your details aren’t complete"</b>
                                    <p>{format!("Missing: {}.", missing.join(", "))}</p>
                                    <a class="pbtn pri" href="/me">"Complete your profile"</a>
                                </div>
                            }.into_any()
                        };
                        view! {
                            <main class="phone">
                                <div class="ptop">
                                    <div class="co"><span aria-hidden="true">{ini(&company)}</span>{company}</div>
                                    <span class="av me" role="img" aria-label=format!("{first} {last}")>{ini(&format!("{first} {last}"))}</span>
                                </div>
                                <h1 class="px-5 pt-2 text-xl font-semibold">{format!("{hello}, {first}")}</h1>
                                <section class="psec" aria-label="To do">{task}</section>
                            </main>
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="phone p-5"><Alert message=Signal::stored(Some(m))/></main> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    #[test]
    fn greets_by_the_hour() {
        let g = super::greeting;
        assert_eq!(
            [g(0), g(11), g(12), g(17), g(18), g(23)],
            [
                "Good morning",
                "Good morning",
                "Good afternoon",
                "Good afternoon",
                "Good evening",
                "Good evening"
            ]
        );
    }
}
