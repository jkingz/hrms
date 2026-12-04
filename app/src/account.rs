//! E6 Account (#115): download my data, change password, sign out. Complete without JavaScript.

use crate::{Alert, INTERNAL, failure};
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;

/// What `GET /me/data.zip` packs: JSON files as (name, text), and Documents as (name in the
/// zip, storage key).
#[cfg(feature = "ssr")]
pub struct Export {
    pub files: Vec<(&'static str, String)>,
    pub documents: Vec<(String, String)>,
}

/// The signed-in User's own data (`DownloadOwnData`), in full: their record, bank and ID,
/// pay, history, leave and requests, plus their Documents. None when not allowed. Reading
/// bank, ID and pay is logged like a reveal (TRD §4).
#[cfg(feature = "ssr")]
pub async fn export(c: &mut sqlx::PgConnection, user: &str) -> sqlx::Result<Option<Export>> {
    use crate::authorize::{Action, Target, actor, authorize};
    let me = actor(c, user).await?;
    let own = Target::Employee {
        id: me.employee_id,
        manager_id: None,
    };
    if authorize(&me, Action::DownloadOwnData, &own).is_err() {
        return Ok(None);
    }
    export_of(c, user, &me.employee_id.to_string())
        .await
        .map(Some)
}

/// HR's copy of an archived Employee's data (`DownloadEmployeeData`, #116): the same zip as
/// their own E6 download, and the download itself is in the Access log. None for anyone else,
/// or for an Employee who isn't archived.
#[cfg(feature = "ssr")]
pub async fn export_archived(
    c: &mut sqlx::PgConnection,
    user: &str,
    employee: &str,
) -> sqlx::Result<Option<Export>> {
    use crate::authorize::{Action, Target, actor, authorize};
    let me = actor(c, user).await?;
    let Ok(id) = employee.parse() else {
        return Ok(None);
    };
    let them = Target::Employee {
        id,
        manager_id: None,
    };
    if authorize(&me, Action::DownloadEmployeeData, &them).is_err() {
        return Ok(None);
    }
    let archived: bool = sqlx::query_scalar(
        "select exists (select from employee e join company co on co.id = e.company_id
                        where e.id = $1::uuid and e.delete_after is null
                          and e.end_date < (now() at time zone co.time_zone)::date)",
    )
    .bind(employee)
    .fetch_one(&mut *c)
    .await?;
    if !archived {
        return Ok(None);
    }
    crate::employees::log_view(c, user, employee, "data_download").await?;
    export_of(c, user, employee).await.map(Some)
}

/// Everything `GET /me/data.zip` holds for Employee `id`, read as `user`, who is allowed.
#[cfg(feature = "ssr")]
async fn export_of(c: &mut sqlx::PgConnection, user: &str, id: &str) -> sqlx::Result<Export> {
    let id = id.to_owned();
    let json = async |c: &mut sqlx::PgConnection, sql: &'static str| -> sqlx::Result<String> {
        sqlx::query_scalar(sql).bind(&id).fetch_one(c).await
    };
    let record = json(c, "select jsonb_pretty(jsonb_build_object(
            'employee', (select to_jsonb(e) from employee e where e.id = $1::uuid),
            'emergency_contacts', (select coalesce(jsonb_agg(to_jsonb(x) order by x.sort_order), '[]')
                                   from emergency_contact x where x.employee_id = $1::uuid),
            'bank_and_id', (select to_jsonb(s) from employee_sensitive s where s.employee_id = $1::uuid),
            'pay', (select coalesce(jsonb_agg(to_jsonb(p) order by p.effective_date), '[]')
                    from pay_rate p where p.employee_id = $1::uuid)))").await?;
    let history = json(
        c,
        "select jsonb_pretty(coalesce(jsonb_agg(to_jsonb(f) order by f.id), '[]'))
        from field_change f where f.employee_id = $1::uuid",
    )
    .await?;
    let leave = json(
        c,
        "select jsonb_pretty(coalesce(jsonb_agg(to_jsonb(l) order by l.start_date), '[]'))
        from leave_request l where l.employee_id = $1::uuid",
    )
    .await?;
    let requests = json(c, "select jsonb_pretty(coalesce(jsonb_agg(to_jsonb(r) || jsonb_build_object('items',
            (select coalesce(jsonb_agg(to_jsonb(i)), '[]') from change_request_item i where i.request_id = r.id))
            order by r.submitted_at), '[]'))
        from change_request r where r.employee_id = $1::uuid").await?;
    let (pay, bank): (bool, bool) = sqlx::query_as(
        "select exists (select 1 from pay_rate where employee_id = $1::uuid),
                exists (select 1 from employee_sensitive where employee_id = $1::uuid)",
    )
    .bind(&id)
    .fetch_one(&mut *c)
    .await?;
    for (field, present) in [("pay", pay), ("bank_and_id", bank)] {
        if present {
            crate::employees::log_view(c, user, &id, field).await?;
        }
    }
    let docs: Vec<(String, String)> = sqlx::query_as(
        "select id::text, filename from document where employee_id = $1::uuid order by uploaded_at",
    )
    .bind(&id)
    .fetch_all(&mut *c)
    .await?;
    let mut documents = Vec::new();
    for (n, (doc, filename)) in docs.into_iter().enumerate() {
        // sensitive kinds are logged inside `download`
        if let Some((_, _, key)) = crate::documents::download(c, user, &doc).await? {
            let safe: String = filename
                .chars()
                .map(|ch| {
                    if ch.is_ascii_alphanumeric() || "._-".contains(ch) {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect();
            documents.push((format!("documents/{}-{safe}", n + 1), key));
        }
    }
    Ok(Export {
        files: vec![
            ("record.json", record),
            ("history.json", history),
            ("leave.json", leave),
            ("requests.json", requests),
        ],
        documents,
    })
}

/// Sets a new password for the signed-in User (`ChangeOwnPassword`) after checking the current
/// one, signs out their other sessions, and logs the change without its values.
// shortcut: no attempt limit on the current password, upgrade with the sign-in throttle if abused
#[server]
pub async fn change_password(current: String, password: String) -> Result<(), ServerFnError> {
    use crate::authorize::{Action, Target, actor, authorize};
    use crate::{auth, db::in_company};
    let pool = expect_context::<sqlx::PgPool>();
    let cookies = auth::request_cookies().await;
    let Some((company, user)) = auth::session(&pool, cookies.as_deref())
        .await
        .map_err(|e| crate::internal("change password", e))?
    else {
        return Err(ServerFnError::new("Sign in to change your password."));
    };
    if let Some(problem) = auth::password_problem(&password) {
        return Err(ServerFnError::new(problem));
    }
    let hash: Option<String> = in_company(&pool, &company, async |c| {
        let me = actor(c, &user).await?;
        let own = Target::Employee {
            id: me.employee_id,
            manager_id: None,
        };
        if authorize(&me, Action::ChangeOwnPassword, &own).is_err() {
            return Ok::<_, sqlx::Error>(None);
        }
        sqlx::query_scalar("select password_hash from app_user where id = $1::uuid")
            .bind(&user)
            .fetch_one(c)
            .await
    })
    .await
    .map_err(|e| crate::internal("change password", e))?;
    if !auth::password_matches(current, hash.clone()).await {
        // the same change sent twice (a double click before the page hydrates) is done already
        if auth::password_matches(password.clone(), hash).await {
            leptos_axum::redirect("/me/account?changed=1");
            return Ok(());
        }
        return Err(ServerFnError::new("That isn't your current password."));
    }
    let new = auth::hash_password(password)
        .await
        .ok_or_else(|| ServerFnError::new(INTERNAL))?;
    let keep = auth::session_hash(cookies.as_deref());
    in_company(&pool, &company, async |c| {
        sqlx::query("update app_user set password_hash = $2 where id = $1::uuid")
            .bind(&user)
            .bind(&new)
            .execute(&mut *c)
            .await?;
        sqlx::query(
            "delete from session where user_id = $1::uuid and token_hash is distinct from $2",
        )
        .bind(&user)
        .bind(keep)
        .execute(&mut *c)
        .await?;
        // no values: a password never goes in history
        sqlx::query(
            "insert into field_change (company_id, employee_id, entity, entity_id, field, source,
                                       changed_by, changed_by_name)
             select u.company_id, u.employee_id, 'app_user', u.id, 'password', 'self_service',
                    u.id, e.first_name || ' ' || e.last_name
             from app_user u join employee e on e.id = u.employee_id where u.id = $1::uuid",
        )
        .bind(&user)
        .execute(c)
        .await?;
        Ok::<_, sqlx::Error>(())
    })
    .await
    .map_err(|e| crate::internal("change password", e))?;
    leptos_axum::redirect("/me/account?changed=1");
    Ok(())
}

/// E6: the Account page.
#[component]
pub fn Account() -> impl IntoView {
    let change = ServerAction::<ChangePassword>::new();
    let sign_out = ServerAction::<crate::SignOut>::new();
    let query = use_query_map();
    const BOX: &str = "min-h-12 w-full rounded-md border border-line-input bg-surface px-3 text-base focus:border-action focus:outline-2 focus:outline-action";
    view! {
        <Title text="Account — HRMS"/>
        <main class="phone">
            <div class="px-5 pt-3"><a class="link inline-flex min-h-11 items-center" href="/me">"‹ My profile"</a></div>
            <h1 class="px-5 text-lg font-semibold">"Account"</h1>
            <Show when=move || query.read().get("changed").is_some()>
                <p role="status" class="mx-5 my-3 rounded-md border border-line px-3 py-2 text-sm">"Password changed. Your other devices are signed out."</p>
            </Show>
            <section class="psec">
                <h2 class="text-sm font-semibold">"Your data"</h2>
                <p class="text-sm text-ink-3">"A zip of your record, history, leave, requests and documents. It is made when you ask and never kept."</p>
                <a class="pbtn pri" href="/me/data.zip" download>"Download my data"</a>
            </section>
            <section class="psec">
                <h2 class="text-sm font-semibold">"Change password"</h2>
                <ActionForm action=change attr:class="grid gap-4" attr:novalidate=true>
                    <Alert message=Signal::derive(move || failure(change.value().get()))/>
                    <label class="grid gap-1.5 text-sm font-medium text-ink-2" for="current">
                        "Current password"
                        <input id="current" name="current" type="password" required autocomplete="current-password" class=BOX/>
                    </label>
                    <label class="grid gap-1.5 text-sm font-medium text-ink-2" for="password">
                        "New password"
                        <input id="password" name="password" type="password" required autocomplete="new-password" class=BOX aria-describedby="password-hint"/>
                        <span id="password-hint" class="text-xs font-normal text-ink-3">"At least 12 characters. A short phrase works well."</span>
                    </label>
                    <button type="submit" class="pbtn pri" disabled=move || change.pending().get()>"Change password"</button>
                </ActionForm>
            </section>
            <section class="psec">
                <ActionForm action=sign_out>
                    <button type="submit" class="pbtn" disabled=move || sign_out.pending().get()>"Sign out"</button>
                </ActionForm>
            </section>
        </main>
    }
}
