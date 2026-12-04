//! An Ask (#114): HR asks an Employee for a missing detail or a Document of a kind, from S9 or
//! S12's done state. It shows as a task at the top of E1 and E3 and as a Notification, and is
//! done once the Employee sends what it names. S12's Ask and the Employee's task work without
//! JavaScript.

use crate::{Alert, LABEL, failure};
use leptos::form::ActionForm;
use leptos::prelude::*;

/// What HR can ask for besides a Document kind: (Completeness item, tray field, as a phrase).
pub(crate) const ASKABLE: [(&str, &str, &str); 7] = [
    ("Phone", "phone", "mobile phone"),
    ("Address", "address", "home address"),
    ("Date of birth", "date_of_birth", "date of birth"),
    ("Bank account", "bank_account_number", "bank account"),
    ("National ID", "national_id", "national ID"),
    ("Tax ID", "tax_id", "tax ID"),
    ("Emergency contact", "contact:new.name", "emergency contact"),
];

/// An open Ask as E1 and E3 show it: (what to do, its link, its button, asked on, who asked,
/// HR's note).
pub type Asked = (String, String, String, String, String, Option<String>);

/// S9's Ask section: the Employee's first name, what can be asked for as (field, label), and
/// the open Asks as (label, asked on).
pub type Choices = (String, Vec<(String, String)>, Vec<(String, String)>);

/// HR asks Employee `employee` for `what`: a field of `ASKABLE` or `document:<kind id>`, with an
/// optional note they see. Asking again while it's open changes nothing.
#[server]
pub async fn ask(
    employee: String,
    what: String,
    #[server(default)] note: String,
) -> Result<(), ServerFnError> {
    let r = crate::auth::in_session(async |c, user| {
        store::ask(c, &user, &employee, &what, note.trim()).await
    })
    .await
    .map_err(|e| crate::internal("ask", e))?;
    match r {
        Some(Ok(())) => Ok(()),
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new("Sign in to ask.")),
    }
}

/// S9's Ask section for Employee `employee`, for HR admins; an error for anyone else.
#[server]
pub async fn ask_choices(employee: String) -> Result<Choices, ServerFnError> {
    crate::auth::in_session(async |c, user| store::choices(c, &user, &employee).await)
        .await
        .map_err(|e| crate::internal("ask choices", e))?
        .flatten()
        .ok_or_else(|| ServerFnError::new(store::ONLY_HR))
}

#[cfg(feature = "ssr")]
pub mod store {
    use super::{ASKABLE, Asked, Choices};
    use crate::authorize::{Action, actor, authorize};
    use sqlx::PgConnection;

    pub(crate) const ONLY_HR: &str = "Only HR admins can ask for details.";

    /// Whether `user` may ask Employee `employee`; None when there's no such Employee.
    async fn allowed(
        c: &mut PgConnection,
        user: &str,
        employee: &str,
    ) -> sqlx::Result<Option<bool>> {
        let manager: Option<Option<String>> =
            sqlx::query_scalar("select manager_id::text from employee where id::text = $1")
                .bind(employee)
                .fetch_optional(&mut *c)
                .await?;
        let Some(manager_id) = manager else {
            return Ok(None);
        };
        let me = actor(c, user).await?;
        let target = crate::employee_target(employee, manager_id)?;
        Ok(Some(authorize(&me, Action::AskEmployee, &target).is_ok()))
    }

    /// What `what` is called in a sentence; None when it can't be asked for.
    async fn phrase(c: &mut PgConnection, what: &str) -> sqlx::Result<Option<String>> {
        if let Some(kind) = what.strip_prefix("document:") {
            return sqlx::query_scalar(
                "select lower(name) from document_kind where id::text = $1 and archived_at is null",
            )
            .bind(kind)
            .fetch_optional(c)
            .await;
        }
        Ok(ASKABLE
            .iter()
            .find(|(_, f, _)| *f == what)
            .map(|(.., p)| (*p).to_owned()))
    }

    /// Opens an Ask, with its Field history row and a Notification for the Employee's User, in
    /// the caller's transaction. `Err` is the refusal, with nothing written.
    pub async fn ask(
        c: &mut PgConnection,
        user: &str,
        employee: &str,
        what: &str,
        note: &str,
    ) -> sqlx::Result<Result<(), String>> {
        match allowed(c, user, employee).await? {
            None => return Ok(Err(crate::NO_ONE.to_owned())),
            Some(false) => return Ok(Err(ONLY_HR.to_owned())),
            Some(true) => {}
        }
        if !crate::employees::lock(c, employee).await? {
            return Ok(Err(crate::NO_ONE.to_owned()));
        }
        let Some(phrase) = phrase(c, what).await? else {
            return Ok(Err("Choose what to ask for.".to_owned()));
        };
        if note.chars().count() > 500 {
            return Ok(Err("Keep the note to 500 characters.".to_owned()));
        }
        let asked: Option<String> = sqlx::query_scalar(
            "insert into ask (company_id, employee_id, field, note, asked_by, asked_by_name)
             select e.company_id, e.id, $2, nullif($3, ''), u.id, he.first_name || ' ' || he.last_name
             from employee e, app_user u join employee he on he.id = u.employee_id
             where e.id::text = $1 and u.id = $4::uuid
             on conflict (employee_id, field) where done_at is null do nothing
             returning id::text",
        )
        .bind(employee)
        .bind(what)
        .bind(note)
        .bind(user)
        .fetch_optional(&mut *c)
        .await?;
        // open already: nothing new to tell them
        let Some(id) = asked else {
            return Ok(Ok(()));
        };
        sqlx::query(
            "insert into field_change (company_id, employee_id, entity, entity_id, field, new_value,
                                       source, changed_by, changed_by_name)
             select company_id, employee_id, 'ask', id, field, 'open', 'manual', asked_by, asked_by_name
             from ask where id = $1::uuid",
        )
        .bind(&id)
        .execute(&mut *c)
        .await?;
        sqlx::query(
            "insert into notification (company_id, user_id, kind, subject_type, subject_id, body)
             select a.company_id, u.id, 'ask', 'ask', a.id,
                    he.first_name || ' in HR asked for your ' || $2 || '.'
             from ask a join app_user u on u.employee_id = a.employee_id
             join app_user hu on hu.id = a.asked_by join employee he on he.id = hu.employee_id
             where a.id = $1::uuid",
        )
        .bind(&id)
        .bind(&phrase)
        .execute(c)
        .await
        .map(|_| Ok(()))
    }

    /// Employee `id`'s open Asks, oldest first, as E1 and E3 show them.
    pub async fn open(c: &mut PgConnection, id: &str, fmt: &str) -> sqlx::Result<Vec<Asked>> {
        // field, note, who asked, asked on, the Document kind's name
        type Row = (String, Option<String>, String, String, Option<String>);
        let rows: Vec<Row> = sqlx::query_as(
            "select a.field, a.note, a.asked_by_name,
                    (a.asked_at at time zone co.time_zone)::date::text, lower(k.name)
             from ask a join company co on co.id = a.company_id
             left join document_kind k on 'document:' || k.id::text = a.field
             where a.employee_id::text = $1 and a.done_at is null order by a.asked_at",
        )
        .bind(id)
        .fetch_all(c)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(field, note, by, on, kind)| {
                let (what, href, button) = match (field.strip_prefix("document:"), kind) {
                    (Some(k), Some(kind)) => (
                        format!("Upload your {kind}"),
                        format!("/me/documents?kind={k}"),
                        format!("Upload {kind}"),
                    ),
                    _ => {
                        let (_, f, p) = ASKABLE.iter().find(|(_, f, _)| *f == field)?;
                        (
                            format!("Add your {p}"),
                            format!("/me/edit/{f}"),
                            format!("Add {p}"),
                        )
                    }
                };
                Some((what, href, button, crate::format::date(&on, fmt), by, note))
            })
            .collect())
    }

    /// Marks done the open Asks of Employee `id` that `fields` answer, sent in Change request
    /// `request`, with a Field history row each. Any emergency contact field answers an Ask for
    /// an emergency contact.
    pub async fn clear(
        c: &mut PgConnection,
        user: &str,
        id: &str,
        fields: &[String],
        request: &str,
    ) -> sqlx::Result<()> {
        let mut fields = fields.to_vec();
        if fields.iter().any(|f| f.starts_with("contact:")) {
            fields.push("contact:new.name".to_owned());
        }
        let done: Vec<(String, String)> = sqlx::query_as(
            "update ask set done_at = now()
             where employee_id::text = $1 and done_at is null and field = any($2)
             returning id::text, field",
        )
        .bind(id)
        .bind(&fields)
        .fetch_all(&mut *c)
        .await?;
        for (ask, field) in done {
            let e = ("ask", ask.as_str(), field.as_str());
            crate::tray::audit(c, user, id, e, (Some("open"), Some("done")), request).await?;
        }
        Ok(())
    }

    /// S9's Ask section for Employee `employee`; None for anyone who may not ask.
    pub async fn choices(
        c: &mut PgConnection,
        user: &str,
        employee: &str,
    ) -> sqlx::Result<Option<Choices>> {
        if allowed(c, user, employee).await? != Some(true) {
            return Ok(None);
        }
        let (first, fmt): (String, String) = sqlx::query_as(
            "select e.first_name, co.date_format from employee e join company co on co.id = e.company_id
             where e.id::text = $1",
        )
        .bind(employee)
        .fetch_one(&mut *c)
        .await?;
        // an archived Employee has no Completeness and can't be asked
        let Some(missing) = crate::employees::missing(c, employee).await? else {
            return Ok(Some((first, Vec::new(), Vec::new())));
        };
        let kinds: Vec<(String, String)> = sqlx::query_as(
            "select 'document:' || id::text, name from document_kind where archived_at is null order by name",
        )
        .fetch_all(&mut *c)
        .await?;
        let open: Vec<(String, String)> = sqlx::query_as(
            "select a.field, (a.asked_at at time zone co.time_zone)::date::text
             from ask a join company co on co.id = a.company_id
             where a.employee_id::text = $1 and a.done_at is null order by a.asked_at",
        )
        .bind(employee)
        .fetch_all(&mut *c)
        .await?;
        let label = |f: &str| {
            ASKABLE
                .iter()
                .find(|(_, a, _)| *a == f)
                .map(|(item, ..)| (*item).to_owned())
                .or_else(|| kinds.iter().find(|(k, _)| k == f).map(|(_, n)| n.clone()))
        };
        let asked = |f: &str| open.iter().any(|(o, _)| o == f);
        let options = ASKABLE
            .iter()
            .filter(|(item, f, _)| missing.iter().any(|m| m == item) && !asked(f))
            .map(|(item, f, _)| ((*f).to_owned(), (*item).to_owned()))
            .chain(kinds.iter().filter(|(k, _)| !asked(k)).cloned())
            .collect();
        let open = open
            .iter()
            .filter_map(|(f, on)| Some((label(f)?, crate::format::date(on, &fmt))))
            .collect();
        Ok(Some((first, options, open)))
    }
}

/// S9's Ask section (#114): what's open, and a form to ask for a missing detail or a Document.
/// Shows nothing to anyone who may not ask.
// shortcut: needs JavaScript, as all of S9 does (it streams out of order); render S9 in order to drop that
#[component]
pub fn AskSection(employee: String) -> impl IntoView {
    let act = ServerAction::<Ask>::new();
    let id = employee.clone();
    let data = Resource::new(
        move || act.version().get(),
        move |_| ask_choices(id.clone()),
    );
    view! {
        <Suspense fallback=|| ()>
            {move || {
                let employee = employee.clone();
                Suspend::new(async move {
                    let (first, options, open) = data.await.ok()?;
                    if options.is_empty() && open.is_empty() {
                        return None;
                    }
                    let open = (!open.is_empty()).then(|| view! {
                        <ul class="grid gap-1 text-sm text-ink-2">
                            {open.into_iter().map(|(what, on)| view! { <li>{format!("{what}: asked {on}")}</li> }).collect_view()}
                        </ul>
                    });
                    let form = (!options.is_empty()).then(|| view! {
                        <ActionForm action=act attr:novalidate=true attr:class="grid max-w-120 gap-3">
                            <input type="hidden" name="employee" value=employee.clone()/>
                            <Alert message=Signal::derive(move || failure(act.value().get()))/>
                            <label class=LABEL>
                                "What to ask for"
                                <select name="what" class="h-(--size-input) rounded-sm border border-line-input bg-surface px-2.5 text-md text-ink focus:border-action focus:outline-2 focus:outline-action">
                                    {options.into_iter().map(|(f, l)| view! { <option value=f>{l}</option> }).collect_view()}
                                </select>
                            </label>
                            <label class=LABEL>
                                {format!("Note for {first} (optional)")}
                                <textarea name="note" rows="2" class="w-full rounded-sm border border-line-input px-2.5 py-2 text-md text-ink"></textarea>
                            </label>
                            <button type="submit" class="btn justify-self-start" disabled=move || act.pending().get()
                                aria-busy=move || act.pending().get().to_string()>{format!("Ask {first}")}</button>
                        </ActionForm>
                    });
                    Some(view! {
                        <section aria-labelledby="ask-h" class="grid max-w-250 gap-3 rounded-lg border border-line bg-surface px-6 py-5">
                            <h2 id="ask-h" class="text-lg font-semibold text-ink">"Ask for something missing"</h2>
                            {open}
                            {form}
                        </section>
                    })
                })
            }}
        </Suspense>
    }
}
