//! Invites (#94, TRD §3, F2): HR issues a one-time link from S9, the Employee accepts it on S2.
//! The token is shown once; only its SHA-256 is stored. An Invite is an `app_user` with no
//! password yet (Login status "invited") plus an `invite` row. A reset link (#96) is the same
//! row for a User who has a password: accepting it sets a new one and ends their other sessions.
// shortcut: no audit of who issued a link until M8, and issuing writes no `field_change` row.

use crate::{Alert, INTERNAL, PasswordField, Skeleton, failure};
use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

#[cfg(feature = "ssr")]
const DENIED_INVITE: &str = "Only HR admins can invite people.";
const ASK_HR: &str = "Ask HR for a new link";
const ASK_HR_WHY: &str = "This link has expired, was already used, or isn't valid. Your HR admin can send you a new one.";

/// Where an Employee's login stands on S9: "none", "invited", "active" or "disabled"; for an
/// invite, its expiry in the Company's date format and whether that has passed.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Login {
    pub login: String,
    pub expires: Option<String>,
    pub expired: bool,
}

#[cfg(feature = "ssr")]
pub use ssr::*;

#[cfg(feature = "ssr")]
mod ssr {
    use super::{DENIED_INVITE, Login};
    use crate::authorize::{Action, Target, actor, authorize};
    use crate::{auth, format};
    use sqlx::{PgConnection, PgPool};

    /// Login status and invite expiry of a current Employee, for an HR admin (`Invite`); None
    /// for anyone else, or when the Employee isn't current.
    pub async fn state(c: &mut PgConnection, user: &str, id: &str) -> sqlx::Result<Option<Login>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::Invite, &Target::Company).is_err() {
            return Ok(None);
        }
        let row: Option<(String, Option<String>, bool, String)> = sqlx::query_as(
            "select case when u.id is null then 'none' when u.disabled_at is not null then 'disabled'
                         when u.password_hash is null then 'invited' else 'active' end,
                    i.expires_at::date::text, coalesce(i.expires_at <= now(), false), c.date_format
             from employee e
             join company c on c.id = e.company_id
             left join app_user u on u.employee_id = e.id
             left join lateral (select expires_at from invite
                                where employee_id = e.id and used_at is null
                                order by expires_at desc limit 1) i on true
             where e.id = $1::uuid and e.delete_after is null",
        )
        .bind(id)
        .fetch_optional(c)
        .await?;
        Ok(row.map(|(login, expires, expired, fmt)| Login {
            expires: expires
                .filter(|_| login == "invited")
                .map(|d| format::date(&d, &fmt)),
            login,
            expired,
        }))
    }

    /// Invites an Employee, or resends, or resets the password of one who has a login: a new
    /// token valid 7 days, the old ones revoked. Returns the token, shown to HR once; or why not.
    /// The login is the work email, Role Employee.
    pub async fn issue(
        c: &mut PgConnection,
        user: &str,
        id: &str,
    ) -> sqlx::Result<Result<String, &'static str>> {
        let me = actor(c, user).await?;
        if authorize(&me, Action::Invite, &Target::Company).is_err() {
            return Ok(Err(DENIED_INVITE));
        }
        let existing: Option<bool> = sqlx::query_scalar(
            "select disabled_at is null from app_user where employee_id = $1::uuid",
        )
        .bind(id)
        .fetch_optional(&mut *c)
        .await?;
        match existing {
            Some(true) => {}
            Some(false) => return Ok(Err("This person's login is disabled.")),
            None => {
                // a conflict is the work email belonging to an enabled User, here or in another
                // Company: the same refusal either way, so it never names the other Company
                let made: Option<String> = sqlx::query_scalar(
                    "insert into app_user (company_id, employee_id, email)
                     select company_id, id, work_email from employee where id = $1::uuid and delete_after is null
                     on conflict do nothing returning id::text",
                )
                .bind(id)
                .fetch_optional(&mut *c)
                .await?;
                if made.is_none() {
                    let current: bool = sqlx::query_scalar(
                        "select exists (select from employee where id = $1::uuid and delete_after is null)",
                    )
                    .bind(id)
                    .fetch_one(&mut *c)
                    .await?;
                    return Ok(Err(if current {
                        "That work email already has a login, so it can't be invited."
                    } else {
                        crate::NO_ONE
                    }));
                }
            }
        }
        sqlx::query(
            "update invite set expires_at = now() where employee_id = $1::uuid and used_at is null and expires_at > now()",
        )
        .bind(id)
        .execute(&mut *c)
        .await?;
        let token = auth::new_token()?;
        sqlx::query(
            "insert into invite (token_hash, company_id, employee_id, created_by, expires_at)
             select $2, company_id, id, $3::uuid, now() + interval '7 days' from employee where id = $1::uuid",
        )
        .bind(id)
        .bind(auth::token_hash(&token))
        .bind(user)
        .execute(c)
        .await?;
        Ok(Ok(token))
    }

    /// The Company of a live invite (unused, unexpired), None for any other token. The invite
    /// table has no RLS, so this is the lookup that finds the tenant.
    pub async fn company_of(pool: &PgPool, token: &str) -> sqlx::Result<Option<String>> {
        sqlx::query_scalar(
            "select company_id::text from invite where token_hash = $1 and used_at is null and expires_at > now()",
        )
        .bind(auth::token_hash(token))
        .fetch_optional(pool)
        .await
    }

    /// S2's content for a live link: the Company's name, who sent it and whether it resets a
    /// password. None when its User is disabled or its Employee is archived.
    pub async fn info(
        c: &mut PgConnection,
        token: &str,
    ) -> sqlx::Result<Option<(String, String, bool)>> {
        sqlx::query_as(
            "select co.name, coalesce(nullif(trim(ie.first_name || ' ' || ie.last_name), ''), 'your HR team'),
                    u.password_hash is not null
             from invite i
             join employee e on e.id = i.employee_id and e.delete_after is null
             join app_user u on u.employee_id = e.id and u.disabled_at is null
             join company co on co.id = e.company_id
             left join app_user iu on iu.id = i.created_by
             left join employee ie on ie.id = iu.employee_id
             where i.token_hash = $1 and i.used_at is null and i.expires_at > now()",
        )
        .bind(auth::token_hash(token))
        .fetch_optional(c)
        .await
    }

    /// Sets the password for a live link's User, ends their other sessions and uses the link up,
    /// returning the User's id; None, with nothing written, when it can't be accepted.
    pub async fn accept(
        c: &mut PgConnection,
        token: &str,
        password_hash: &str,
    ) -> sqlx::Result<Option<String>> {
        let hash = auth::token_hash(token);
        let user: Option<String> = sqlx::query_scalar(
            "update app_user u set password_hash = $2
             where u.employee_id = (select employee_id from invite
                                    where token_hash = $1 and used_at is null and expires_at > now() for update)
               and u.disabled_at is null
               and exists (select from employee e where e.id = u.employee_id and e.delete_after is null)
             returning u.id::text",
        )
        .bind(&hash)
        .bind(password_hash)
        .fetch_optional(&mut *c)
        .await?;
        if let Some(u) = &user {
            sqlx::query("update invite set used_at = now() where token_hash = $1")
                .bind(&hash)
                .execute(&mut *c)
                .await?;
            sqlx::query("delete from session where user_id = $1::uuid")
                .bind(u)
                .execute(c)
                .await?;
        }
        Ok(user)
    }
}

/// S9's Login status, for an HR admin (`Invite`); None for anyone else.
#[server]
pub async fn invite_state(id: String) -> Result<Option<Login>, ServerFnError> {
    crate::auth::in_session(async |c, user| ssr::state(c, &user, &id).await)
        .await
        .map(Option::flatten)
        .map_err(|e| crate::internal("invite state", e))
}

/// Invite, Resend or Reset password (`Invite`): returns the full one-time link, which is never stored.
#[server]
pub async fn issue_invite(id: String) -> Result<String, ServerFnError> {
    // the Origin header is always on a server-function call (CSRF check), so it names this site
    let origin = leptos_axum::extract::<axum::http::HeaderMap>()
        .await
        .ok()
        .and_then(|h| Some(h.get(axum::http::header::ORIGIN)?.to_str().ok()?.to_owned()))
        .unwrap_or_default();
    let r = crate::auth::in_session(async |c, user| ssr::issue(c, &user, &id).await)
        .await
        .map_err(|e| crate::internal("invite", e))?;
    match r {
        Some(Ok(token)) => Ok(format!("{origin}/invite/{token}")),
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(DENIED_INVITE)),
    }
}

/// S2's Company and inviter for a live invite; None is the "Ask HR for a new link" screen.
/// No session: the token is the credential.
#[server]
pub async fn invite_info(token: String) -> Result<Option<(String, String, bool)>, ServerFnError> {
    use crate::db::in_company;
    let pool = expect_context::<sqlx::PgPool>();
    let Some(company) = ssr::company_of(&pool, &token)
        .await
        .map_err(|e| crate::internal("invite", e))?
    else {
        return Ok(None);
    };
    in_company(&pool, &company, async |c| ssr::info(c, &token).await)
        .await
        .map_err(|e| crate::internal("invite", e))
}

/// S2's submit: sets the password, uses the invite up and signs the Employee in. Per-address
/// limited with sign-in (`server/src/http.rs`).
#[server]
pub async fn accept_invite(token: String, password: String) -> Result<(), ServerFnError> {
    use crate::{auth, db::in_company};
    let pool = expect_context::<sqlx::PgPool>();
    let ask = || ServerFnError::new(ASK_HR);
    let Some(company) = ssr::company_of(&pool, &token)
        .await
        .map_err(|e| crate::internal("accept invite", e))?
    else {
        return Err(ask());
    };
    if let Some(problem) = auth::password_problem(&password) {
        return Err(ServerFnError::new(problem));
    }
    let hash = auth::hash_password(password)
        .await
        .ok_or_else(|| ServerFnError::new(INTERNAL))?;
    let cookie = in_company(&pool, &company, async |c| {
        match ssr::accept(c, &token, &hash).await? {
            Some(user) => auth::start_session(c, &user).await.map(Some),
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| crate::internal("accept invite", e))?
    .ok_or_else(ask)?;
    crate::set_cookie(&cookie);
    leptos_axum::redirect("/");
    Ok(())
}

/// S9's Login section for an HR admin: Invite, then the link once with Copy; later "Invited,
/// expires <date>" with Resend. Renders nothing for anyone else.
// shortcut: the link and Copy need JavaScript; without it Invite works but the link isn't shown.
#[component]
pub fn InviteSection(id: String) -> impl IntoView {
    let issue = ServerAction::<IssueInvite>::new();
    let state = Resource::new(
        {
            let id = id.clone();
            move || (id.clone(), issue.version().get())
        },
        |(id, _)| invite_state(id),
    );
    let copied = RwSignal::new(false);
    view! {
        <Suspense fallback=|| view! { <Skeleton/> }>
            {move || Suspend::new({
                let id = id.clone();
                async move {
                    let s = match state.await {
                        Ok(Some(s)) => s,
                        Ok(None) => return ().into_any(),
                        Err(e) => {
                            let m = failure(Some(Err::<(), _>(e))).unwrap_or_else(|| INTERNAL.into());
                            return view! { <Alert message=Signal::stored(Some(m))/> }.into_any();
                        }
                    };
                    let status = match s.login.as_str() {
                        "none" => "No login yet".to_owned(),
                        "invited" if s.expired => format!("Invite expired {}", s.expires.clone().unwrap_or_default()),
                        "invited" => format!("Invited, expires {}", s.expires.clone().unwrap_or_default()),
                        "disabled" => "Login disabled".to_owned(),
                        _ => "Active".to_owned(),
                    };
                    // an active User gets a reset link; the link is the same kind of thing as an invite
                    let label = match s.login.as_str() {
                        "none" => Some(("Invite", "Inviting")),
                        "invited" => Some(("Resend", "Sending")),
                        "active" => Some(("Reset password", "Sending")),
                        _ => None,
                    };
                    view! {
                        <section class="max-w-200 rounded-lg border border-line bg-surface px-6 py-5" aria-labelledby="login-h">
                            <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
                                <h2 id="login-h" class="text-lg font-semibold text-ink">"Login"</h2>
                                <span class="text-sm text-ink-2">{status}</span>
                                {label.map(|(idle, busy)| view! {
                                    <ActionForm action=issue attr:class="ml-auto">
                                        <input type="hidden" name="id" value=id.clone()/>
                                        <button type="submit" class="btn" disabled=move || issue.pending().get()
                                            aria-busy=move || issue.pending().get().to_string()>
                                            {move || if issue.pending().get() { busy } else { idle }}
                                        </button>
                                    </ActionForm>
                                })}
                            </div>
                            <Alert message=Signal::derive(move || failure(issue.value().get()))/>
                            {move || issue.value().get().and_then(Result::ok).map(|link| {
                                let shown = link.clone();
                                view! {
                                    <div class="mt-3 grid gap-2">
                                        <label class="text-sm font-medium text-ink-2" for="invite-link">"One-time link"</label>
                                        <div class="flex gap-2">
                                            <input id="invite-link" readonly class="h-(--size-input) min-w-0 flex-1 rounded-sm border border-line-input px-2.5 text-sm text-ink" value=shown/>
                                            <button type="button" class="btn" on:click=move |_| {
                                                #[cfg(feature = "hydrate")]
                                                copy(&link);
                                                copied.set(true);
                                            }>"Copy"</button>
                                        </div>
                                        <p class="text-sm text-ink-3" role="status">
                                            {move || if copied.get() { "Copied" } else { "Shown once. Send it to them, valid for 7 days. Resend makes a new one." }}
                                        </p>
                                    </div>
                                }
                            })}
                        </section>
                    }
                    .into_any()
                }
            })}
        </Suspense>
    }
}

/// Puts `text` on the clipboard.
#[cfg(feature = "hydrate")]
fn copy(text: &str) {
    use leptos::web_sys::js_sys::{Function, Reflect};
    let Some(window) = leptos::web_sys::window() else {
        return;
    };
    // no `Navigator` or `Clipboard` binding is enabled, so reach navigator.clipboard.writeText by name
    let clipboard = Reflect::get(&window, &"navigator".into())
        .and_then(|n| Reflect::get(&n, &"clipboard".into()))
        .ok();
    let write = clipboard
        .as_ref()
        .and_then(|c| Reflect::get(c, &"writeText".into()).ok())
        .and_then(|f| f.dyn_into::<Function>().ok());
    if let (Some(c), Some(f)) = (clipboard, write) {
        let _ = f.call1(&c, &text.into());
    }
}

#[cfg(feature = "hydrate")]
use leptos::wasm_bindgen::JsCast;

/// S2, mobile-first (`docs/design-system.md`): the Company, who invited you, and a password.
#[component]
pub fn InvitePage() -> impl IntoView {
    let params = use_params_map();
    let token = move || params.read().get("token").unwrap_or_default();
    let info = Resource::new(token, invite_info);
    let accept = ServerAction::<AcceptInvite>::new();
    view! {
        <Title text="Set your password — HRMS"/>
        <main class="min-h-screen bg-surface px-5 py-8 min-[768px]:grid min-[768px]:place-items-center min-[768px]:bg-transparent">
            <div class="mx-auto w-full max-w-[420px] min-[768px]:rounded-lg min-[768px]:border min-[768px]:border-line min-[768px]:bg-surface min-[768px]:p-8">
                <Suspense fallback=|| view! { <Skeleton bare=true/> }>
                    {move || Suspend::new(async move {
                        match info.await {
                            Ok(Some((company, by, reset))) => view! {
                                <p class="text-sm font-semibold text-ink-2">{company}</p>
                                <h1 class="mb-1 text-xl font-semibold text-ink">
                                    {if reset { "Set a new password" } else { "Set your password" }}
                                </h1>
                                <p class="mb-6 text-ink-2">{if reset { format!("Sent by {by}") } else { format!("Invited by {by}") }}</p>
                                <ActionForm action=accept attr:class="grid gap-4" attr:novalidate=true>
                                    <Alert message=Signal::derive(move || failure(accept.value().get()))/>
                                    <input type="hidden" name="token" value=token()/>
                                    <PasswordField autocomplete="new-password"
                                        hint="At least 12 characters. A short phrase works well"/>
                                    <button type="submit" class="btn pri mt-1 min-h-12 w-full justify-center"
                                        disabled=move || accept.pending().get()
                                        aria-busy=move || accept.pending().get().to_string()>
                                        {move || if accept.pending().get() { "Setting your password" } else { "Set password & continue" }}
                                    </button>
                                </ActionForm>
                            }.into_any(),
                            Ok(None) => view! {
                                <h1 class="mb-2 text-xl font-semibold text-ink">{ASK_HR}</h1>
                                <p class="text-ink-2">{ASK_HR_WHY}</p>
                            }.into_any(),
                            Err(_) => view! { <Alert message=Signal::stored(Some(INTERNAL.to_owned()))/> }.into_any(),
                        }
                    })}
                </Suspense>
            </div>
        </main>
    }
}

use leptos_meta::Title;
