//! S12 Review change request (#109): an Employee's Change request of several Proposed changes,
//! opened from the S7 inbox. HR keeps or declines each one (with a note the Employee sees on E3)
//! and decides the whole request at once. One plain form, so it works without JavaScript.
// shortcut: no document viewer (E4, #112) and no bank or ID fields (#111); the design's J/K keys are left out

use crate::{Alert, Failed, INTERNAL, LABEL, Skeleton, failure, hr_page, signed_in};
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A Change request as S12 shows it. `decided_by` names the HR admin who decided it when that
/// wasn't the one looking; `missing` is what the record still misses (Completeness).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Review {
    pub request: String,
    pub employee: String,
    pub who: String,
    pub first: String,
    pub title: String,
    pub sent: String,
    pub decided: bool,
    pub decided_by: Option<String>,
    pub items: Vec<Proposed>,
    pub missing: Vec<String>,
    /// The fields HR has an open Ask for (#114)
    pub asked: Vec<String>,
}

/// One Proposed change: its label, before and after as shown, and its decision ("pending",
/// "approved" or "declined", with HR's note).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proposed {
    pub id: String,
    /// When the record changed after the Employee sent this: who changed it, and its value now.
    pub conflict: Option<(String, String)>,
    /// A Bank and ID change (#111): `was` and `new` are masked, and `new` has its own Reveal.
    pub sensitive: bool,
    /// An upload waiting for HR (#112): (Proposed change, whether it's an image to preview,
    /// whether its kind is sensitive).
    pub file: Option<(String, bool, bool)>,
    pub contact: bool,
    pub label: String,
    pub was: Option<String>,
    pub new: Option<String>,
    pub status: String,
    pub note: Option<String>,
}

#[cfg(feature = "ssr")]
const ONLY_HR: &str = "Only HR admins can decide changes.";

/// The Change request `request`, for HR admins; None when there's no such request.
#[server]
pub async fn change_request(request: String) -> Result<Option<Review>, ServerFnError> {
    crate::auth::in_session(async |c, user| crate::decide::review(c, &user, &request).await)
        .await
        .map_err(|e| crate::internal("change request", e))?
        .flatten()
        .ok_or_else(|| ServerFnError::new(ONLY_HR))
}

/// HR's decision on request `request`: `verdicts[i<item>]` is "keep" or "decline", and a declined
/// one needs `notes[i<item>]`. A kept change the record changed under since it was sent is
/// approved only with `anyway[i<item>]`. Every change is decided at once, or none is.
// the `i`: serde_qs reads a key starting with a digit as a number, which most uuids do
#[server]
pub async fn decide_request(
    request: String,
    #[server(default)] verdicts: BTreeMap<String, String>,
    #[server(default)] notes: BTreeMap<String, String>,
    #[server(default)] anyway: BTreeMap<String, String>,
) -> Result<(), ServerFnError> {
    let failed =
        |why: &str| ServerFnError::new(format!("Couldn't approve: {why} Nothing was changed."));
    let declined: Vec<(String, String)> = verdicts
        .into_iter()
        .filter(|(_, v)| v == "decline")
        .map(|(key, _)| {
            let note = notes.get(&key).cloned().unwrap_or_default();
            (key.strip_prefix('i').unwrap_or(&key).to_owned(), note)
        })
        .collect();
    let anyway: Vec<String> = anyway
        .into_keys()
        .map(|key| key.strip_prefix('i').unwrap_or(&key).to_owned())
        .collect();
    let r = crate::auth::in_session(async |c, user| {
        crate::decide::decide_request(c, &user, &request, &declined, &anyway).await
    })
    .await
    .map_err(|e| {
        crate::internal("decide request", e);
        failed("something went wrong on our side.")
    })?;
    match r.flatten() {
        Some(Ok(_)) => Ok(()),
        Some(Err(m)) => Err(failed(&m)),
        None => Err(ServerFnError::new(ONLY_HR)),
    }
}

#[component]
pub fn ReviewPage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let params = use_params_map();
    let decide = ServerAction::<DecideRequest>::new();
    let ask = ServerAction::<crate::ask::Ask>::new();
    let request = Resource::new(
        // refetched once decided, into the done state, and after an Ask; a refusal keeps the
        // form and its error
        move || {
            let done = matches!(decide.value().get(), Some(Ok(())));
            (
                params.read().get("id").unwrap_or_default(),
                done,
                ask.version().get(),
            )
        },
        |(id, ..)| change_request(id),
    );
    view! {
        <Title text="Review changes — HRMS"/>
        // a Transition, so deciding doesn't blank the page while it reloads
        <Transition fallback=|| view! { <div class="p-6"><Skeleton/></div> }>
            {move || Suspend::new(async move {
                let page = match request.await {
                    Ok(Some(r)) if r.decided => view! { <Decided r ask/> }.into_any(),
                    Ok(Some(r)) => view! { <Sheet r decide/> }.into_any(),
                    Ok(None) => view! {
                        <h1 class="text-xl font-semibold text-ink">"This request isn't here"</h1>
                        <p class="text-ink-2">"It may have been withdrawn. Nothing you saved is affected."</p>
                        <a class="btn justify-self-start" href="/">"Back to inbox"</a>
                    }
                    .into_any(),
                    r => {
                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                        view! { <Failed message=m retry=move |_| request.refetch() page=true/> }.into_any()
                    }
                };
                hr_page(me.await, page)
            })}
        </Transition>
    }
}

/// An upload's file below what the Employee typed (#112): an image shows here, a PDF or HEIC
/// opens in a new tab. A sensitive kind's file is a logged reveal (TRD §4), so it only opens
/// when asked for.
// shortcut: PDFs open in a tab, not inline: file responses refuse framing (STRICT_CSP); allow 'self' framing for them to show PDFs here
#[component]
fn FilePreview(item: String, image: bool, sensitive: bool) -> impl IntoView {
    let href = format!("/changes/{item}/file");
    view! {
        <div class="grid justify-items-start gap-2 sm:col-span-3">
            {(image && !sensitive).then(|| view! {
                <img src=href.clone() alt="The uploaded file" class="max-h-96 max-w-full rounded-md border border-line"/>
            })}
            // a file, not a page: `rel=external` keeps the router out of it
            <a href=href target="_blank" rel="external noopener" class="link text-sm">
                {if sensitive { "Open the file. Your name is logged" } else { "Open the file" }}
            </a>
        </div>
    }
}

/// The request's header: who sent it, their job title, when, and their profile.
#[component]
fn Head(r: Review, heading: String) -> impl IntoView {
    view! {
        <div>
            <h1 class="text-xl font-semibold text-ink">{heading}</h1>
            <p class="mt-1 text-ink-2">
                {(!r.title.is_empty()).then(|| format!("{} · ", r.title))}{format!("sent {}", r.sent)}
                " · "<a class="font-medium underline" href=format!("/people/{}", r.employee)>"Open profile"</a>
            </p>
        </div>
    }
}

/// The pending request: each Proposed change by section, kept or declined with a note, and
/// one button that decides them all.
#[component]
fn Sheet(r: Review, decide: ServerAction<DecideRequest>) -> impl IntoView {
    let n = r.items.len();
    // the items marked Decline, for the button's label
    let declined = RwSignal::new(BTreeSet::<String>::new());
    let label = move || match declined.read().len() {
        0 if n == 1 => "Approve".to_owned(),
        _ if n == 1 => "Decline".to_owned(),
        0 => format!("Approve all {n}"),
        d => format!("Approve {}, decline {d}", n - d),
    };
    let pending = move || decide.pending().get();
    let first = r.first.clone();
    let section = |contact: bool| {
        let rows = r
            .items
            .iter()
            .filter(|i| i.contact == contact)
            .map(|i| {
                let id = i.id.clone();
                let (keep, drop) = (id.clone(), id.clone());
                view! {
                    <li class="group grid gap-2 border-t border-line-2 px-5 py-3 first:border-t-0 sm:grid-cols-[180px_minmax(0,1fr)_auto] sm:items-center">
                        <span class="text-sm text-ink-3 group-has-[[value=decline]:checked]:font-semibold group-has-[[value=decline]:checked]:text-pending">{i.label.clone()}</span>
                        <span class="font-medium text-ink group-has-[[value=decline]:checked]:text-ink-3 group-has-[[value=decline]:checked]:line-through">
                            {i.was.clone().map(|w| view! { <s class="font-normal text-ink-3">{w}</s>" "<span aria-label="changed to">"→"</span>" " })}
                            {if i.sensitive {
                                view! { <crate::inbox::RevealNew item=i.id.clone() label=i.label.clone() masked=i.new.clone()/> }.into_any()
                            } else {
                                i.new.clone().unwrap_or_else(|| "removed".into()).into_any()
                            }}
                        </span>
                        <fieldset class="flex gap-3 text-sm">
                            <legend class="sr-only">{i.label.clone()}</legend>
                            <label class="flex items-center gap-1.5">
                                <input type="radio" name=format!("verdicts[i{id}]") value="keep" checked
                                    on:change=move |_| { declined.update(|d| { d.remove(&keep); }); }/>
                                "Keep"
                            </label>
                            <label class="flex items-center gap-1.5">
                                <input type="radio" name=format!("verdicts[i{id}]") value="decline"
                                    on:change=move |_| { declined.update(|d| { d.insert(drop.clone()); }); }/>
                                "Decline"
                            </label>
                        </fieldset>
                        <label class=format!("{LABEL} hidden group-has-[[value=decline]:checked]:flex sm:col-span-3")>
                            {format!("Note for {first}, who will see it")}
                            <textarea class="w-full rounded-sm border border-line-input px-2.5 py-2 text-md text-ink" name=format!("notes[i{id}]") rows="2"></textarea>
                        </label>
                        {i.file.clone().map(|(item, image, sensitive)| view! { <FilePreview item image sensitive/> })}
                        {i.conflict.clone().map(|(who, now)| view! {
                            <input type="hidden" name=format!("anyway[i{}]", i.id) value="on"/>
                            <p class="grid gap-0.5 rounded-md border border-danger-line bg-danger-tint px-3.5 py-2.5 text-sm text-danger sm:col-span-3">
                                <b class="font-semibold text-ink">{format!("{who} changed this after {first} sent it.")}</b>
                                <span>{format!("On the record now: {now}. Keep replaces it, and both stay in the history.")}</span>
                            </p>
                        })}
                    </li>
                }
            })
            .collect_view();
        view! { <ul>{rows}</ul> }
    };
    let personal = r.items.iter().any(|i| !i.contact).then(|| section(false));
    let contact = r.items.iter().any(|i| i.contact).then(|| section(true));
    let heading = match &r.items[..] {
        [i] if i.file.is_some() => format!("{} sent a {}", r.who, i.label.to_lowercase()),
        [_] => format!("{} sent 1 change", r.who),
        _ => format!("{} sent {n} changes", r.who),
    };
    // what the Employee still has to add (HR sets the rest)
    let missing: Vec<String> = r
        .missing
        .iter()
        .filter(|m| !crate::phone::SET_BY_HR.contains(&m.as_str()))
        .cloned()
        .collect();
    let section_h = "px-5 pt-4 pb-1.5 text-xs font-semibold text-ink-3";
    view! {
        <Head r=r.clone() heading/>
        <ActionForm action=decide attr:novalidate=true attr:class="grid max-w-190 rounded-lg border border-line bg-surface">
            <input type="hidden" name="request" value=r.request.clone()/>
            {personal.map(|s| {
                let docs = r.items.iter().filter(|i| !i.contact).all(|i| i.file.is_some());
                view! { <h2 class=section_h>{if docs { "Documents" } else { "Personal details" }}</h2>{s} }
            })}
            {contact.map(|s| view! { <h2 class=section_h>"Emergency contact"</h2>{s} })}
            {(!missing.is_empty()).then(|| view! {
                <p class="mx-5 my-3 rounded-md border border-pending-line bg-pending-tint px-3.5 py-2.5 text-sm text-pending">
                    {format!("{} not added yet. {} can add it from their phone.", missing.join(", "), r.first)}
                </p>
            })}
            <div class="grid gap-3 border-t border-line px-5 py-4">
                <Alert message=Signal::derive(move || failure(decide.value().get()))/>
                <div class="flex flex-wrap items-center gap-3">
                    <span class="mr-auto text-sm text-ink-2" aria-live="polite">
                        {move || match declined.read().len() {
                            0 => format!("{n} look right"),
                            d => format!("{} look right · {d} declined", n - d),
                        }}
                    </span>
                    // shortcut: without JavaScript the label stays "Approve all N" whatever is marked; the decision still follows the marks
                    <button type="submit" class="btn pri" disabled=pending aria-busy=move || pending().to_string()>{label}</button>
                </div>
            </div>
        </ActionForm>
    }
}

/// A decided request. For the HR admin who decided it, the done state: how many changes joined
/// the record, the new Completeness, and an Ask for each detail still missing (#114). For anyone
/// else, who decided it.
#[component]
fn Decided(r: Review, ask: ServerAction<crate::ask::Ask>) -> impl IntoView {
    let first = r.first.clone();
    let asks = crate::ask::ASKABLE
        .iter()
        .filter(|(item, f, _)| r.missing.iter().any(|m| m == item) && !r.asked.iter().any(|a| a == f))
        .map(|(_, f, phrase)| {
            let employee = r.employee.clone();
            let label = format!("Ask {first} for their {phrase}");
            view! {
                <ActionForm action=ask>
                    <input type="hidden" name="employee" value=employee/>
                    <input type="hidden" name="what" value=*f/>
                    <button type="submit" class="btn" disabled=move || ask.pending().get()>{label}</button>
                </ActionForm>
            }
        })
        .collect_view();
    let asked: Vec<&str> = crate::ask::ASKABLE
        .iter()
        .filter(|(_, f, _)| r.asked.iter().any(|a| a == f))
        .map(|(.., phrase)| *phrase)
        .collect();
    let asked = (!asked.is_empty()).then(|| {
        view! {
            <p class="text-ink-2">{format!("Asked {} for their {}.", r.first, asked.join(", "))}</p>
        }
    });
    let approved = r.items.iter().filter(|i| i.status == "approved").count();
    let declined = r.items.len() - approved;
    // Completeness counts 11 items (employees::MISSING)
    let complete = (11 - r.missing.len().min(11)) * 100 / 11;
    let actions = view! {
        <div class="flex flex-wrap gap-2">
            <a class="btn pri" href="/">"Back to inbox"</a>
            <a class="btn" href=format!("/people/{}", r.employee)>"Open profile"</a>
        </div>
    };
    match r.decided_by.clone() {
        Some(by) => view! {
            <Head r=r.clone() heading=format!("{} sent {} changes", r.who, r.items.len())/>
            <p role="status" class="max-w-190 rounded-md border border-line bg-surface px-4 py-3 text-ink-2">
                {format!("{by} decided this request already, so there's nothing left to do here.")}
            </p>
            {actions}
        }
        .into_any(),
        None => view! {
            <div role="status" class="grid max-w-190 gap-2 rounded-lg border border-line bg-surface px-6 py-5">
                <h1 class="text-xl font-semibold text-ink">
                    {format!("{approved} {} joined {}'s record", if approved == 1 { "change" } else { "changes" }, r.who)}
                </h1>
                {(declined > 0).then(|| view! {
                    <p class="text-ink-2">{format!("{declined} declined: {} sees your note on their profile.", r.first)}</p>
                })}
                <p class="text-ink-2">{format!("Profile {complete}% complete.")}</p>
                {asked}
            </div>
            <div class="flex flex-wrap gap-2">{actions}{asks}</div>
        }
        .into_any(),
    }
}
