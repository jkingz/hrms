//! The Employee phone app (M4, design-system §11, `designs/phone.css`): the bottom tab bar and
//! E1 Home (#105). Complete without JavaScript.

use crate::{Alert, Destination, Failed, INTERNAL, Record, failure};
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_params_map, use_query_map};

/// E1's data: Company, the Employee's first and last name, the greeting for the hour in the
/// Company's time zone, and the items of their own Completeness still missing.
pub type E1 = (String, String, String, String, Vec<String>);

/// An Employee's changes tray (#107): unsent edits as (field, new value), and sent ones HR has
/// yet to decide as (field, was, new value, sent on as an ISO date), the Company's date format,
/// and the first name of the Company's HR admin.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Changes {
    pub draft: Vec<(String, Option<String>)>,
    pub pending: Vec<(String, Option<String>, Option<String>, String)>,
    /// HR's last decision on a field: (field, "approved" or "declined", HR's note, decided on)
    pub decided: Vec<(String, String, Option<String>, String)>,
    pub date_format: String,
    pub hr: Option<String>,
    /// Uploads HR returned (#112), for the "returned" task: (kind id, kind, HR's note)
    pub returned: Vec<(String, String, String)>,
    /// What HR asked for and is still open (#114), for its task
    pub asked: Vec<crate::ask::Asked>,
}

/// The Bank and ID fields an Employee may propose (#111), as (`employee_sensitive` column,
/// label). Their values are only ever shown masked.
// shortcut: account name, bank and routing code aren't proposable yet; add them when E3 shows them
pub(crate) const BANK: [(&str, &str); 3] = [
    ("bank_account_number", "Bank account"),
    ("national_id", "National ID"),
    ("tax_id", "Tax ID"),
];

/// What a field of the tray is called; contacts' fields are `contact:<id>.<part>`.
pub(crate) fn label(field: &str) -> &'static str {
    if let Some((_, l)) = BANK.iter().find(|(f, _)| *f == field) {
        return l;
    }
    if field.starts_with("document:") {
        return "Document";
    }
    match field.rsplit('.').next().unwrap_or(field) {
        "phone" if field.starts_with("contact:") => "Emergency phone",
        "phone" => "Mobile phone",
        "personal_email" => "Personal email",
        "address" => "Home address",
        "date_of_birth" => "Date of birth",
        "name" => "Emergency contact name",
        _ => "Emergency contact relationship",
    }
}

/// A field's value as shown: dates in the Company's format.
pub(crate) fn shown(field: &str, v: &str, date_format: &str) -> String {
    if field == "date_of_birth" {
        crate::format::date(v, date_format)
    } else {
        v.to_owned()
    }
}

/// Completeness items HR sets; the rest the Employee fills in themselves (GLOSSARY).
pub(crate) const SET_BY_HR: [&str; 4] = ["Job title", "Department", "Employment type", "Pay"];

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

/// The signed-in User's own changes tray. Only ever their own record.
#[server]
pub async fn my_changes() -> Result<Changes, ServerFnError> {
    use crate::authorize::{Action, Target, actor, authorize};
    let r = crate::auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let own = Target::Employee {
            id: me.employee_id,
            manager_id: None,
        };
        if authorize(&me, Action::ProposePersonalEdit, &own).is_err() {
            return Ok(None);
        }
        crate::tray::mine(c, &me.employee_id.to_string())
            .await
            .map(Some)
    })
    .await
    .map_err(|e| crate::internal("my changes", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Sign in to see your changes."))
}

/// Puts one edit of the signed-in User's own record in their tray (`ProposePersonalEdit`, or
/// `ProposeSensitiveEdit` for Bank and ID), then shows E3.
#[server]
pub async fn propose_edit(
    field: String,
    #[server(default)] value: String,
) -> Result<(), ServerFnError> {
    use crate::authorize::{Action, Target, actor, authorize};
    let r = crate::auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let own = Target::Employee {
            id: me.employee_id,
            manager_id: None,
        };
        let action = if BANK.iter().any(|(f, _)| *f == field) {
            Action::ProposeSensitiveEdit
        } else {
            Action::ProposePersonalEdit
        };
        if authorize(&me, action, &own).is_err() {
            return Ok(Err("You can only change your own details.".to_owned()));
        }
        crate::tray::propose(c, &user, &me.employee_id.to_string(), &field, &value).await
    })
    .await
    .map_err(|e| crate::internal("propose edit", e))?;
    match r {
        Some(Ok(())) => {
            leptos_axum::redirect("/me");
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new("Sign in to change your details.")),
    }
}

/// Sends the signed-in User's tray to HR (`ProposePersonalEdit`), then shows E3 with the count.
#[server]
pub async fn send_changes() -> Result<(), ServerFnError> {
    use crate::authorize::{Action, Target, actor, authorize};
    let r = crate::auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let own = Target::Employee {
            id: me.employee_id,
            manager_id: None,
        };
        if authorize(&me, Action::ProposePersonalEdit, &own).is_err() {
            return Ok(Err("You can only send your own changes.".to_owned()));
        }
        crate::tray::send(c, &user, &me.employee_id.to_string()).await
    })
    .await
    .map_err(|e| crate::internal("send changes", e))?;
    match r {
        Some(Ok(n)) => {
            leptos_axum::redirect(&format!("/me?sent={n}"));
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new("Sign in to send your changes.")),
    }
}

/// E4's data (#112): the Employee's Documents, their uploads waiting for HR as (kind · filename,
/// sent on), and the Document kinds they can send.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct OwnDocuments {
    pub docs: Vec<crate::Doc>,
    pub waiting: Vec<(String, String)>,
    pub kinds: Vec<(String, String)>,
}

/// E4 for the signed-in User's own record (`ViewDocuments`, `ProposeDocument`).
#[server]
pub async fn my_documents() -> Result<OwnDocuments, ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        let Some(kinds) = crate::documents::own_kinds(c, &user).await? else {
            return Ok(None);
        };
        let me = crate::authorize::actor(c, &user).await?;
        let id = me.employee_id.to_string();
        let Some(docs) = crate::documents::list(c, &user, &id).await? else {
            return Ok(None);
        };
        let changes = crate::tray::mine(c, &id).await?;
        let fmt = changes.date_format.clone();
        let waiting = changes
            .pending
            .into_iter()
            .filter(|(f, ..)| f.starts_with("document:"))
            .map(|(_, _, new, on)| (new.unwrap_or_default(), crate::format::date(&on, &fmt)))
            .collect();
        Ok(Some(OwnDocuments {
            docs,
            waiting,
            kinds,
        }))
    })
    .await
    .map_err(|e| crate::internal("my documents", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Sign in to see your documents."))
}

/// E5's list (#113): what happened, the day in the Company's format, and whether it was unread.
pub type Note = (String, String, bool);

/// E5 for the signed-in User (`ViewOwnNotifications`): their own Notifications, newest first.
/// Reading them marks them read.
#[server]
pub async fn my_notifications() -> Result<Vec<Note>, ServerFnError> {
    use crate::authorize::{Action, Target, actor, authorize};
    let r = crate::auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let own = Target::Employee {
            id: me.employee_id,
            manager_id: None,
        };
        if authorize(&me, Action::ViewOwnNotifications, &own).is_err() {
            return Ok(None);
        }
        // shortcut: the newest 100 only; page them if anyone keeps more
        let rows: Vec<(String, String, String, bool)> = sqlx::query_as(
            "select n.body, (n.created_at at time zone co.time_zone)::date::text, co.date_format,
                    n.read_at is null
             from notification n join company co on co.id = n.company_id
             where n.user_id = $1::uuid order by n.created_at desc limit 100",
        )
        .bind(&user)
        .fetch_all(&mut *c)
        .await?;
        sqlx::query(
            "update notification set read_at = now() where user_id = $1::uuid and read_at is null",
        )
        .bind(&user)
        .execute(&mut *c)
        .await?;
        Ok(Some(
            rows.into_iter()
                .map(|(body, on, fmt, unread)| (body, crate::format::date(&on, &fmt), unread))
                .collect(),
        ))
    })
    .await
    .map_err(|e| crate::internal("my notifications", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Sign in to see your notifications."))
}

/// The count on the Notifications tab: the signed-in User's unread Notifications.
#[server]
pub async fn unread_count() -> Result<i64, ServerFnError> {
    use crate::authorize::{Action, Target, actor, authorize};
    let r = crate::auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        let own = Target::Employee {
            id: me.employee_id,
            manager_id: None,
        };
        if authorize(&me, Action::ViewOwnNotifications, &own).is_err() {
            return Ok(None);
        }
        sqlx::query_scalar(
            "select count(*) from notification where user_id = $1::uuid and read_at is null",
        )
        .bind(&user)
        .fetch_one(c)
        .await
        .map(Some)
    })
    .await
    .map_err(|e| crate::internal("unread count", e))?;
    r.flatten()
        .ok_or_else(|| ServerFnError::new("Sign in to see your notifications."))
}

/// E1 and E3's task for each open Ask (#114): what HR asked for, and the button that does it.
fn asked(changes: &Changes) -> impl IntoView + use<> {
    changes
        .asked
        .iter()
        .map(|(what, href, button, on, by, note)| {
            let why = match note {
                Some(n) => format!("{by} in HR: {n}"),
                None => format!("{by} in HR asked for it."),
            };
            view! {
                <section class="psec">
                    <div class="task">
                        <span class="from">{format!("Asked {on}")}</span>
                        <b>{what.clone()}</b>
                        <p>{why}</p>
                        <a class="pbtn pri" href=href.clone()>{button.clone()}</a>
                    </div>
                </section>
            }
        })
        .collect_view()
}

/// E1 and E3's task for each upload HR returned (#112): HR's note, and "Upload again".
fn returned(changes: &Changes) -> impl IntoView + use<> {
    changes
        .returned
        .iter()
        .map(|(kind_id, kind, note)| {
            view! {
                <section class="psec">
                    <div class="ret" role="alert">
                        <b>{format!("Your {} was returned", kind.to_lowercase())}</b>
                        <p>{note.clone()}</p>
                        <a class="pbtn pri" href=format!("/me/documents?kind={kind_id}")>"Upload again"</a>
                    </div>
                </section>
            }
        })
        .collect_view()
}

/// The value of an E3 row, or "Missing" when there is none.
fn value_view(v: Option<String>) -> AnyView {
    match v {
        // a masked Bank and ID value (TRD §4) reads as "Hidden", with its last 4 when it shows them
        Some(v) if v.starts_with("••••") => {
            let aria = v
                .strip_prefix("•••• ")
                .map_or("Hidden".to_owned(), |t| format!("Hidden, ends in {t}"));
            view! { <b class="tracking-[.14em] text-ink-2" role="img" aria-label=aria>{v}</b> }
                .into_any()
        }
        Some(v) => view! { <b class="break-words">{v}</b> }.into_any(),
        None => view! { <b class="text-ink-3">"Missing"</b> }.into_any(),
    }
}

/// One read-only E3 row: label above the value.
#[component]
fn Row(label: String, value: Option<String>) -> impl IntoView {
    view! { <div class="prow"><span><small>{label}</small>{value_view(value)}</span></div> }
}

/// One E3 row the Employee can change: a link to its edit screen, "Changed, not sent yet" while
/// it's in the tray, and a "With HR" chip, since when and what it was, once sent.
#[component]
fn FieldRow(
    label: &'static str,
    field: String,
    value: Option<String>,
    changes: Changes,
) -> impl IntoView {
    let fmt = changes.date_format.as_str();
    if let Some((_, was, new, since)) = changes.pending.iter().find(|(f, ..)| *f == field) {
        let was = was
            .as_ref()
            .map_or("not set".to_owned(), |w| shown(&field, w, fmt));
        let sub = format!(
            "With HR since {}. Was {was}",
            crate::format::date(since, fmt)
        );
        let new = new.as_ref().map(|n| shown(&field, n, fmt));
        return view! {
            <div class="prow">
                <span><small>{label}</small>{value_view(new)}<small class="fsub">{sub}</small></span>
                <span class="end"><span class="chip">"With HR"</span></span>
            </div>
        }.into_any();
    }
    let href = format!("/me/edit/{field}");
    match changes.draft.iter().find(|(f, _)| *f == field) {
        Some((_, new)) => {
            let new = new.as_ref().map(|n| shown(&field, n, fmt));
            view! {
                <a class="prow changed" href=href>
                    <span><small>{label}</small>{value_view(new)}<small class="fsub text-action">"Changed, not sent yet"</small></span>
                    <span class="chev end" aria-hidden="true">"›"</span>
                </a>
            }.into_any()
        }
        None => {
            let decided =
                changes
                    .decided
                    .iter()
                    .find(|(f, ..)| *f == field)
                    .map(|(_, status, note, on)| {
                        let on = crate::format::date(on, fmt);
                        match (status.as_str(), note) {
                            ("declined", Some(n)) => (format!("Declined {on}. {n}"), "Declined"),
                            _ => (format!("Approved {on}"), "Approved"),
                        }
                    });
            let sub = decided
                .clone()
                .map(|(s, _)| view! { <small class="fsub">{s}</small> });
            view! {
                <a class="prow" href=href>
                    <span><small>{label}</small>{value_view(value)}{sub}</span>
                    <span class="end">
                        {decided.map(|(_, chip)| view! { <span class="chip">{chip}</span> })}
                        <span class="chev" aria-hidden="true">"›"</span>
                    </span>
                </a>
            }
            .into_any()
        }
    }
}

/// The skeleton a phone page shows while it loads.
pub(crate) fn skeleton() -> impl IntoView {
    view! {
        <main class="phone">
            <div class="psec">
                <div class="pcard grid gap-3 p-4" role="status" aria-busy="true" aria-label="Loading">
                    <span class="sk h-4 w-40"></span><span class="sk w-60"></span><span class="sk w-45"></span>
                </div>
            </div>
        </main>
    }
}

/// E3 My profile (#106, #107, #111): the Employee's own record, with Personal, Emergency contact
/// and Bank and ID changeable through the changes tray.
// shortcut: no document tasks yet; they come with #108
#[component]
pub fn Profile() -> impl IntoView {
    let me = Resource::new(|| (), |_| my_profile());
    let send = ServerAction::<SendChanges>::new();
    // read again once sent, so a sent field's Ask task goes (#114)
    let tray = Resource::new(move || send.version().get(), |_| my_changes());
    let sent = use_query_map();
    view! {
        <Title text="My profile — HRMS"/>
        <Suspense fallback=skeleton>
            {move || Suspend::new(async move {
                let changes = tray.await.unwrap_or_default();
                match me.await {
                    Ok(r) => {
                        let get = |f: &str| r.fields.iter().find(|(k, ..)| k == f).and_then(|(.., v)| v.clone());
                        let edit = |fs: &[(&'static str, &'static str)]| fs.iter().map(|&(f, l)| {
                            view! { <FieldRow label=l field=f.to_owned() value=get(f) changes=changes.clone()/> }
                        }).collect_view();
                        let rows = |fs: &[(&str, &str)]| fs.iter().map(|(f, l)| view! { <Row label=l.to_string() value=get(f)/> }).collect_view();
                        let ini: String = r.name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect();
                        let line = [get("job_title"), get("department_id")].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                        let personal = [("phone", "Mobile phone"), ("personal_email", "Personal email"), ("address", "Home address"), ("date_of_birth", "Date of birth")];
                        let hr = [("job_title", "Job title"), ("manager_id", "Manager"), ("start_date", "Start date")];
                        let contacts = r.contacts.clone().unwrap_or_default();
                        let row = |id: &str, part: &str, label: &'static str, v: String| {
                            let v = Some(v).filter(|v| !v.is_empty());
                            view! { <FieldRow label=label field=format!("contact:{id}.{part}") value=v changes=changes.clone()/> }
                        };
                        let contacts = if contacts.is_empty() {
                            [row("new", "name", "Name", String::new()), row("new", "phone", "Phone", String::new())].collect_view().into_any()
                        } else {
                            contacts.into_iter().map(|(id, name, rel, phone)| {
                                [row(&id, "name", "Name", name), row(&id, "relationship", "Relationship", rel), row(&id, "phone", "Phone", phone)]
                            }).collect_view().into_any()
                        };
                        // masked on record, in the tray and with HR alike (#111)
                        let masked = r.sensitive.clone().unwrap_or_default();
                        let bank = BANK.iter().map(|&(f, l)| {
                            let v = masked.iter().find(|(k, _)| k == f).and_then(|(_, m)| m.clone());
                            view! { <FieldRow label=l field=f.to_owned() value=v changes=changes.clone()/> }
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
                        let banner = sent.read().get("sent").and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0).map(|n| {
                            let to = changes.hr.as_ref().map_or("HR".to_owned(), |h| format!("{h} in HR"));
                            let s = if n == 1 { "" } else { "s" };
                            view! { <section class="psec"><p class="okbar" role="status">{format!("{n} change{s} sent to {to}. They stay marked \u{201c}With HR\u{201d} until approved.")}</p></section> }
                        });
                        let ret = (asked(&changes), returned(&changes));
                        let n = changes.draft.len();
                        let tray = (n > 0).then(|| {
                            // shortcut: drafts list in field order, not the order they were made; add a created_at order if it matters
    let names = changes.draft.iter().map(|(f, _)| label(f)).collect::<Vec<_>>().join(" · ");
                            let s = if n == 1 { "" } else { "s" };
                            view! {
                                <div class="tray" role="region" aria-label="Changes to send">
                                    <ActionForm action=send>
                                        <span><b>{format!("{n} change{s} to send")}</b><small>{names}</small></span>
                                        <button type="submit" class="pbtn pri" disabled=move || send.pending().get()>"Send to HR"</button>
                                    </ActionForm>
                                </div>
                            }
                        });
                        view! {
                            <main class="phone" class=("pb-40", n > 0)>
                                <h1 class="px-5 pt-3 text-lg font-semibold">"My profile"</h1>
                                <div class="flex items-center gap-3 px-5 pt-2">
                                    <span class="av size-14 rounded-lg text-lg" aria-hidden="true">{ini}</span>
                                    <div>
                                        <h2 class="text-xl font-semibold">{r.name.clone()}</h2>
                                        <p class="text-sm text-ink-2">{line}</p>
                                    </div>
                                </div>
                                {banner}
                                {ret}
                                <section class="psec">
                                    <Alert message=Signal::derive(move || failure(send.value().get()))/>
                                </section>
                                <section class="psec"><h2>"Personal"</h2><div class="pcard">{edit(&personal)}</div></section>
                                <section class="psec"><h2>"Emergency contact"</h2><div class="pcard">{contacts}</div></section>
                                <section class="psec">
                                    <h2>"Bank and ID"</h2>
                                    <div class="pcard">{bank}</div>
                                    <p class="mt-2 text-xs text-ink-3">"Only you and HR can see this."</p>
                                </section>
                                <section class="psec">
                                    <h2>"Documents"</h2><div class="pcard">{docs}</div>
                                    <a class="pbtn mt-3" href="/me/documents">"Upload a document"</a>
                                </section>
                                <section class="psec"><h2>"Set by HR"</h2><div class="pcard">{rows(&hr)}</div></section>
                                <section class="psec pb-6"><a class="pbtn" href="/me/account">"Account and your data"</a></section>
                                {tray}
                            </main>
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="phone p-5"><Failed message=m retry=move |_| me.refetch() page=true/></main> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

/// The edit screen for one field of E3 (#107): what's typed goes in the tray, not on the record.
#[component]
pub fn EditField() -> impl IntoView {
    let params = use_params_map();
    let me = Resource::new(|| (), |_| my_profile());
    let tray = Resource::new(|| (), |_| my_changes());
    let save = ServerAction::<ProposeEdit>::new();
    view! {
        <Title text="Change a detail — HRMS"/>
        <Suspense fallback=skeleton>
            {move || Suspend::new(async move {
                let field = params.read().get("field").unwrap_or_default();
                let changes = tray.await.unwrap_or_default();
                match me.await {
                    Ok(r) => {
                        // what to start from: what's in the tray, else what's on record
                        let on_record = match field.strip_prefix("contact:").and_then(|f| f.split_once('.')) {
                            Some((id, part)) => r.contacts.clone().unwrap_or_default().into_iter().find(|c| c.0 == id).map(|(_, n, rel, ph)| match part {
                                "name" => n, "relationship" => rel, _ => ph,
                            }),
                            None => r.fields.iter().find(|(k, ..)| *k == field).map(|(_, raw, _)| raw.clone()),
                        };
                        let drafted = changes.draft.iter().find(|(f, _)| *f == field).map(|(_, v)| v.clone().unwrap_or_default());
                        let bank = BANK.iter().any(|(f, _)| *f == field);
                        // a Bank and ID field starts empty: its value never reaches the page (TRD §4)
                        let start = if bank { String::new() } else { drafted.or(on_record).unwrap_or_default() };
                        let name = label(&field);
                        let (kind, auto) = match field.as_str() {
                            "personal_email" => ("email", "email"),
                            "date_of_birth" => ("date", "bday"),
                            f if f.ends_with(".phone") || f == "phone" => ("tel", "tel"),
                            _ => ("text", "off"),
                        };
                        const BOX: &str = "min-h-12 w-full rounded-md border border-line-input bg-surface px-3 text-base focus:border-action focus:outline-2 focus:outline-action";
                        let input = if field == "address" {
                            view! { <textarea id="value" name="value" rows="4" class=BOX autocomplete="street-address">{start}</textarea> }.into_any()
                        } else {
                            view! { <input id="value" name="value" type=kind class=BOX autocomplete=auto value=start/> }.into_any()
                        };
                        view! {
                            <main class="phone">
                                <div class="px-5 pt-3"><a class="link inline-flex min-h-11 items-center" href="/me">"‹ My profile"</a></div>
                                <h1 class="px-5 text-lg font-semibold">{name}</h1>
                                <section class="psec">
                                    <ActionForm action=save attr:class="grid gap-4" attr:novalidate=true>
                                        <Alert message=Signal::derive(move || failure(save.value().get()))/>
                                        <input type="hidden" name="field" value=field/>
                                        <label class="grid gap-1.5 text-sm font-medium text-ink-2" for="value">
                                            {name}
                                            {input}
                                            <span class="text-xs font-normal text-ink-3">
                                                {if bank { "Type the whole number. Once saved it stays hidden, and nothing changes on your record until HR approves it." } else { "Nothing changes on your record until HR approves it." }}
                                            </span>
                                        </label>
                                        <button type="submit" class="pbtn pri" disabled=move || save.pending().get()>"Save change"</button>
                                        <a class="pbtn" href="/me">"Cancel"</a>
                                    </ActionForm>
                                </section>
                            </main>
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="phone p-5"><Failed message=m retry=move |_| me.refetch() page=true/></main> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

/// E4 Documents (#112, not designed: built from E3's patterns): the Employee's Documents and
/// uploads waiting for HR, and an upload form posted to `/api/my-documents`, a plain multipart
/// form that comes back with `?problem=` when it refuses or `?sent=1`. Complete without
/// JavaScript.
#[component]
pub fn Documents() -> impl IntoView {
    let mine = Resource::new(|| (), |_| my_documents());
    let query = use_query_map();
    view! {
        <Title text="Documents — HRMS"/>
        <Suspense fallback=skeleton>
            {move || Suspend::new(async move {
                match mine.await {
                    Ok(m) => {
                        let q = query.read_untracked();
                        let problem = q.get("problem").map(|p| match p.as_str() {
                            "type" => "That file can't be sent. Choose a PDF or a photo (JPEG, PNG, WebP or HEIC).",
                            "size" => "That file is over 10 MB. Choose a smaller one, or take a photo of the page instead.",
                            "kind" => "Choose what kind of document it is.",
                            "date" => "Enter a real expiry date, or leave it blank.",
                            _ => "Choose a file to send.",
                        }.to_owned());
                        let sent = q.get("sent").is_some().then(|| view! {
                            <section class="psec"><p class="okbar" role="status">"Sent to HR. It joins your record once they approve it."</p></section>
                        });
                        let pick = q.get("kind");
                        let sending = crate::sending();
                        let docs = if m.docs.is_empty() && m.waiting.is_empty() {
                            view! { <p class="p-4 text-sm text-ink-2">"No documents yet. Send your first one below."</p> }.into_any()
                        } else {
                            view! {
                                {m.waiting.into_iter().map(|(what, on)| view! {
                                    <div class="prow">
                                        <span><small>"Sent "{on}</small><b class="break-words">{what}</b></span>
                                        <span class="end"><span class="chip pending">"With HR"</span></span>
                                    </div>
                                }).collect_view()}
                                {m.docs.into_iter().map(|d| {
                                    let v = d.expires.map_or(d.filename, |e| format!("Expires {e}"));
                                    view! { <Row label=d.kind value=Some(v)/> }
                                }).collect_view()}
                            }.into_any()
                        };
                        const BOX: &str = "min-h-12 w-full rounded-md border border-line-input bg-surface px-3 text-base focus:border-action focus:outline-2 focus:outline-action";
                        let form = if m.kinds.is_empty() {
                            view! { <p class="text-sm text-ink-2">"HR hasn't set up document kinds yet, so there's nothing to send."</p> }.into_any()
                        } else {
                            view! {
                                <form method="post" action="/api/my-documents" enctype="multipart/form-data" novalidate
                                    class="grid gap-4" aria-label="Send a document" on:submit=move |_| sending.set(true)>
                                    <Alert message=Signal::stored(problem)/>
                                    <label class="grid gap-1.5 text-sm font-medium text-ink-2">
                                        "What it is"
                                        <select class=BOX name="kind">
                                            {m.kinds.into_iter().map(|(k, name)| {
                                                let on = pick.as_deref() == Some(k.as_str());
                                                view! { <option value=k selected=on>{name}</option> }
                                            }).collect_view()}
                                        </select>
                                    </label>
                                    <label class="grid gap-1.5 text-sm font-medium text-ink-2">
                                        "Expires (optional)"
                                        <input class=BOX type="date" name="expires_on"/>
                                    </label>
                                    <label class="grid gap-1.5 text-sm font-medium text-ink-2">
                                        "File"
                                        <input class="text-base text-ink" type="file" name="file" aria-describedby="file-note"
                                            accept=".pdf,.jpg,.jpeg,.png,.webp,.heic,application/pdf,image/jpeg,image/png,image/webp,image/heic"/>
                                        <span id="file-note" class="text-xs font-normal text-ink-3">"A PDF or a photo, up to 10 MB. HR checks it before it joins your record."</span>
                                    </label>
                                    <button type="submit" class="pbtn pri" disabled=move || sending.get()
                                        aria-busy=move || sending.get().to_string()>
                                        {move || if sending.get() { "Sending" } else { "Send to HR" }}
                                    </button>
                                </form>
                            }.into_any()
                        };
                        view! {
                            <main class="phone pb-8">
                                <div class="px-5 pt-3"><a class="link inline-flex min-h-11 items-center" href="/me">"‹ My profile"</a></div>
                                <h1 class="px-5 text-lg font-semibold">"Documents"</h1>
                                {sent}
                                <section class="psec"><div class="pcard">{docs}</div></section>
                                <section class="psec"><h2>"Send a document"</h2>{form}</section>
                            </main>
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="phone p-5"><Failed message=m retry=move |_| mine.refetch() page=true/></main> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

/// E5 Notifications (#113, not designed: built from E3's patterns): HR's decisions on the
/// Employee's changes, newest first, the unread ones marked New. Opening it marks them read.
/// Complete without JavaScript.
// shortcut: decisions on changes only; leave decisions come with M5
#[component]
pub fn Notifications() -> impl IntoView {
    let list = Resource::new(|| (), |_| my_notifications());
    view! {
        <Title text="Notifications — HRMS"/>
        <Suspense fallback=skeleton>
            {move || Suspend::new(async move {
                match list.await {
                    Ok(notes) => {
                        let rows = if notes.is_empty() {
                            view! {
                                <p class="p-4 text-sm text-ink-2">
                                    "Nothing yet. When HR approves or declines a change you sent from "
                                    <a class="link" href="/me">"your profile"</a>", it shows here."
                                </p>
                            }.into_any()
                        } else {
                            notes.into_iter().map(|(body, on, unread)| view! {
                                <div class="prow">
                                    <span><small>{on}</small><b class="break-words">{body}</b></span>
                                    {unread.then(|| view! { <span class="end"><span class="chip pending">"New"</span></span> })}
                                </div>
                            }).collect_view().into_any()
                        };
                        view! {
                            <main class="phone">
                                <h1 class="px-5 pt-4 text-xl font-semibold">"Notifications"</h1>
                                <section class="psec"><div class="pcard">{rows}</div></section>
                            </main>
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="phone p-5"><Failed message=m retry=move |_| list.refetch() page=true/></main> }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

/// The phone's bottom tab bar, in place of the rail below 768px, with the unread count on
/// Notifications.
#[component]
pub fn TabBar(links: &'static [Destination], badge: Option<i64>) -> impl IntoView {
    view! {
        <div class="tabbar md:hidden">
            <nav aria-label="Main">
                {links.iter().map(|&(label, href, icon)| view! {
                    <A href=href exact=true>
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
                            aria-hidden="true" inner_html=icon></svg>
                        {label}
                        {badge.filter(|_| href == "/notifications").map(|n| view! {
                            <span class="sr-only">{format!(", {n} unread")}</span>
                            <span class="dot" aria-hidden="true">{n}</span>
                        })}
                    </A>
                }).collect_view()}
            </nav>
        </div>
    }
}

/// E1 Employee home: their one task, or "Nothing to do".
// shortcut: "Coming up" (holidays and deadlines) isn't built yet; E1 lists the Employee's own leave
#[component]
pub fn Home() -> impl IntoView {
    let home = Resource::new(|| (), |_| my_home());
    let leave = Resource::new(|| (), |_| crate::leave::my_leave());
    let waiting = Resource::new(|| (), |_| my_changes());
    view! {
        <Title text="Home — HRMS"/>
        <Suspense fallback=skeleton>
            {move || Suspend::new(async move {
                match home.await {
                    Ok((company, first, last, hello, missing)) => {
                        let changes = waiting.await.unwrap_or_default();
                        let leave = leave.await.ok().map(crate::leave::on_home);
                        let ret = (asked(&changes), returned(&changes));
                        let fmt = changes.date_format.clone();
                        let waiting = (!changes.pending.is_empty()).then(|| view! {
                            <section class="psec">
                                <h2>"Waiting on someone else"</h2>
                                <div class="pcard">
                                    {changes.pending.iter().map(|(f, _, new, since)| {
                                        let new = new.as_ref().map_or(String::new(), |n| shown(f, n, &fmt));
                                        let sub = format!("{new} · sent {}", crate::format::day_month(since, &fmt));
                                        view! {
                                            <a class="prow" href="/me">
                                                <span><b>{label(f)}</b><small>{sub}</small></span>
                                                <span class="end"><span class="chip pending">"With HR"</span></span>
                                            </a>
                                        }
                                    }).collect_view()}
                                </div>
                            </section>
                        });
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
                                {ret}
                                <section class="psec" aria-label="To do">{task}</section>
                                {leave}
                                {waiting}
                            </main>
                        }.into_any()
                    }
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <main class="phone p-5"><Failed message=m retry=move |_| home.refetch() page=true/></main> }.into_any()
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
