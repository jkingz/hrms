#[cfg(feature = "ssr")]
pub mod auth;
#[cfg(feature = "ssr")]
pub mod authorize;
#[cfg(feature = "ssr")]
pub mod db;
pub mod format;
#[cfg(feature = "ssr")]
pub mod settings;

use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    StaticSegment,
    components::{A, Route, Router, Routes},
};

pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <AutoReload options=options.clone()/>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Stylesheet id="leptos" href="/pkg/hrms.css"/>
        <Title text="HRMS"/>
        <Router>
            <Routes fallback=|| view! { <main>"Page not found."</main> }>
                <Route path=StaticSegment("") view=HomePage/>
                <Route path=StaticSegment("sign-up") view=SignUpPage/>
                <Route path=StaticSegment("sign-in") view=SignInPage/>
                <Route path=StaticSegment("setup") view=SetupPage/>
            </Routes>
        </Router>
    }
}

#[cfg(feature = "ssr")]
const TAKEN: &str =
    "We couldn't create an account with these details. If you already have one, sign in instead.";
#[cfg(feature = "ssr")]
const NO_MATCH: &str =
    "That email and password don't match. Try again, or ask your HR admin for a reset link.";
#[cfg(feature = "ssr")]
const DENIED: &str = "Only HR admins can change company settings.";
const INTERNAL: &str = "Something went wrong on our side. Try again in a minute.";

/// Logs a server-side failure and returns the message people see, which names nothing.
#[cfg(feature = "ssr")]
fn internal(what: &str, e: impl std::fmt::Display) -> ServerFnError {
    tracing::error!("{what}: {e}");
    ServerFnError::new(INTERNAL)
}

#[cfg(feature = "ssr")]
fn set_cookie(cookie: &str) {
    expect_context::<leptos_axum::ResponseOptions>().append_header(
        axum::http::header::SET_COOKIE,
        axum::http::HeaderValue::from_str(cookie).expect("ascii"),
    );
}

/// The Company's name, and whether the User is an HR admin and a Manager (ADR 0003),
/// when this request has a live session.
#[server]
pub async fn signed_in() -> Result<Option<(String, bool, bool)>, ServerFnError> {
    auth::in_session(async |c, user| {
        sqlx::query_as(
            "select c.name, u.role = 'hr_admin',
                    exists (select from employee e where e.manager_id = u.employee_id and e.delete_after is null)
             from app_user u join company c on c.id = u.company_id
             where u.id = $1::uuid",
        )
        .bind(user)
        .fetch_one(c)
        .await
    })
    .await
    .map_err(|e| internal("session", e))
}

/// S1 in sign-up mode (F1): a new Company and its first HR admin, then signed in.
#[server]
pub async fn sign_up(
    first_name: String,
    last_name: String,
    email: String,
    password: String,
    company_name: String,
) -> Result<(), ServerFnError> {
    use auth::SignUpError;
    let form = auth::SignUp {
        first_name,
        last_name,
        email,
        password,
        company_name,
    };
    match auth::sign_up(&expect_context(), form).await {
        Ok(cookie) => {
            set_cookie(&cookie);
            leptos_axum::redirect("/");
            Ok(())
        }
        Err(SignUpError::Invalid(m)) => Err(ServerFnError::new(m)),
        Err(SignUpError::Taken) => Err(ServerFnError::new(TAKEN)),
        Err(SignUpError::Internal) => Err(ServerFnError::new(INTERNAL)),
    }
}

/// S1 in sign-in mode: a fresh session for the right email and password.
#[server]
pub async fn sign_in(email: String, password: String) -> Result<(), ServerFnError> {
    use axum::extract::ConnectInfo;
    let (headers, ConnectInfo(peer)): (axum::http::HeaderMap, ConnectInfo<std::net::SocketAddr>) =
        leptos_axum::extract()
            .await
            .map_err(|e| internal("sign-in", e))?;
    let ip = auth::client_ip(&headers, peer.ip());
    match auth::sign_in(&expect_context(), &email, password, ip).await {
        Ok(Some(cookie)) => {
            set_cookie(&cookie);
            leptos_axum::redirect("/");
            Ok(())
        }
        Ok(None) => Err(ServerFnError::new(NO_MATCH)),
        Err(e) => Err(internal("sign-in", e)),
    }
}

#[server]
pub async fn sign_out() -> Result<(), ServerFnError> {
    let cookies = auth::request_cookies().await;
    let cookie = auth::sign_out(&expect_context(), cookies.as_deref())
        .await
        .map_err(|e| internal("sign-out", e))?;
    set_cookie(&cookie);
    leptos_axum::redirect("/sign-in");
    Ok(())
}

/// The Company's name, currency, date and number format and retention in months, for an
/// HR admin (`ManageSettings`).
#[server]
pub async fn company_settings()
-> Result<Option<(String, String, String, String, i32)>, ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        match authorize(&me, Action::ManageSettings, &Target::Company) {
            Ok(()) => settings::company(c).await.map(Some),
            Err(_) => Ok(None),
        }
    })
    .await
    .map_err(|e| internal("company settings", e))?;
    match r {
        Some(None) => Err(ServerFnError::new(DENIED)),
        r => Ok(r.flatten()),
    }
}

/// S4 step 1. A field that doesn't validate comes back as its name, for the form to mark.
#[server]
pub async fn save_company(
    name: String,
    currency: String,
    date_format: String,
    number_format: String,
    retention_months: String,
) -> Result<(), ServerFnError> {
    use authorize::{Action, Target, actor, authorize};
    let Ok(retention) = retention_months.parse() else {
        return Err(ServerFnError::new("retention_months"));
    };
    let new = (name, currency, date_format, number_format, retention);
    let r = auth::in_session(async |c, user| {
        let me = actor(c, &user).await?;
        if authorize(&me, Action::ManageSettings, &Target::Company).is_err() {
            return Ok(Err(DENIED));
        }
        settings::save_company(c, &user, new).await
    })
    .await
    .map_err(|e| internal("save company", e))?;
    match r {
        Some(Ok(())) => {
            // shortcut: goes to the inbox until #37 adds the Leave policy step
            leptos_axum::redirect("/");
            Ok(())
        }
        Some(Err(m)) => Err(ServerFnError::new(m)),
        None => Err(ServerFnError::new(DENIED)),
    }
}

/// A rail destination: its label, path and 24px icon (from `designs/nav.js` and the E1 tab bar).
type Destination = (&'static str, &'static str, &'static str);

const INBOX: &str = r#"<path d="M4 13h4l2 3h4l2-3h4M4 13l2-8h12l2 8v6H4z"/>"#;
const PEOPLE: &str = r#"<circle cx="9" cy="8" r="3.5"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6M16 4.5a3.5 3.5 0 010 7M21 20c0-2.6-1.6-4.8-4-5.6"/>"#;
const LEAVE: &str =
    r#"<rect x="3.5" y="5" width="17" height="15" rx="2"/><path d="M3.5 10h17M8 3v4M16 3v4"/>"#;
const PAYROLL: &str = r#"<path d="M6 3h9l4 4v14H6zM14 3v5h5M9 13h7M9 17h5"/>"#;
const SETTINGS: &str = r#"<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"/>"#;
const PERSON: &str = r#"<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4.4 3.6-8 8-8s8 3.6 8 8"/>"#;
const HOME: &str = r#"<path d="M3 11l9-7 9 7v9H3z"/>"#;
const BELL: &str = r#"<path d="M6 16V11a6 6 0 1112 0v5l2 2H4zM10 20a2 2 0 004 0"/>"#;

/// The rail per Role (design-system §9). Hiding a destination is a convenience; the server
/// functions behind it still call `authorize()`. Only `/` exists yet; the rest arrive with
/// their screens.
fn destinations(hr: bool, manager: bool) -> &'static [Destination] {
    if hr {
        &[
            ("Inbox", "/", INBOX),
            ("People", "/people", PEOPLE),
            ("Leave", "/leave", LEAVE),
            ("Payroll", "/payroll", PAYROLL),
            ("Settings", "/settings", SETTINGS),
        ]
    } else if manager {
        &[
            ("Inbox", "/", INBOX),
            ("My team", "/team", PEOPLE),
            ("Leave", "/leave", LEAVE),
            ("Me", "/me", PERSON),
        ]
    } else {
        // shortcut: the Employee desktop rail isn't designed; it reuses E1's phone tabs until it is.
        &[
            ("Home", "/", HOME),
            ("Leave", "/leave", LEAVE),
            ("Profile", "/me", PERSON),
            ("Notifications", "/notifications", BELL),
        ]
    }
}

/// The signed-in frame: the rail, the top bar with the breadcrumb, and the page in `<main>`.
// shortcut: the top bar's person search and "?" shortcuts button are left out until they work.
#[component]
fn Shell(rail: &'static [Destination], crumb: &'static str, children: Children) -> impl IntoView {
    view! {
        <div class="app">
            <nav class="nav" aria-label="Main">
                <div class="logo" aria-hidden="true">"H"</div>
                {rail.iter().map(|&(label, href, icon)| view! {
                    <A href=href exact=true>
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"
                            aria-hidden="true" inner_html=icon></svg>
                        {label}
                    </A>
                }).collect_view()}
            </nav>
            <div>
                <header class="top"><span class="crumb"><b>{crumb}</b></span></header>
                <main class="grid gap-2 p-6">{children()}</main>
            </div>
        </div>
    }
}

#[component]
fn HomePage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let sign_out = ServerAction::<SignOut>::new();
    view! {
        <Suspense fallback=|| ()>
            {move || Suspend::new(async move {
                match me.await {
                    Ok(Some((name, hr, manager))) => {
                        let rail = destinations(hr, manager);
                        view! {
                            <Shell rail crumb=rail[0].0>
                                <h1 class="text-xl font-semibold text-ink">{name}</h1>
                                <ActionForm action=sign_out>
                                    <button type="submit" class="btn">"Sign out"</button>
                                </ActionForm>
                            </Shell>
                        }.into_any()
                    }
                    _ => view! {
                        <main class="grid gap-2 p-6">
                            <h1 class="text-xl font-semibold text-ink">"HRMS"</h1>
                            <p class="flex gap-4">
                                <a class="link" href="/sign-in">"Sign in"</a>
                                <a class="link" href="/sign-up">"Create an account"</a>
                            </p>
                        </main>
                    }.into_any(),
                }
            })}
        </Suspense>
    }
}

/// One labelled input; `hint` sits under it and describes it.
#[component]
fn Field(
    label: &'static str,
    name: &'static str,
    #[prop(default = "text")] kind: &'static str,
    autocomplete: &'static str,
    #[prop(optional)] hint: Option<&'static str>,
) -> impl IntoView {
    let hint_id = format!("{name}-hint");
    view! {
        <label class="flex flex-col gap-1.5 text-sm font-medium text-ink-2">
            {label}
            <input class=INPUT type=kind name=name autocomplete=autocomplete required
                aria-describedby=hint.map(|_| hint_id.clone())/>
            {hint.map(|h| view! { <span id=hint_id class="text-xs font-regular text-ink-3">{h}</span> })}
        </label>
    }
}

const INPUT: &str = "h-(--size-input) w-full rounded-sm border border-line-input px-2.5 text-md text-ink \
    focus:border-action focus:outline-2 focus:outline-action";

/// The password input with its Show/Hide button.
#[component]
fn PasswordField(
    autocomplete: &'static str,
    #[prop(optional)] hint: Option<&'static str>,
) -> impl IntoView {
    let shown = RwSignal::new(false);
    view! {
        <div class="flex flex-col gap-1.5 text-sm font-medium text-ink-2">
            <label for="password">"Password"</label>
            <span class="relative">
                <input id="password" class=INPUT.to_owned() + " pr-16" name="password" required
                    type=move || if shown.get() { "text" } else { "password" }
                    autocomplete=autocomplete aria-describedby=hint.map(|_| "password-hint")/>
                <button type="button" aria-pressed=move || shown.get().to_string()
                    class="absolute top-1 right-1 h-7 rounded-xs px-2 text-sm font-medium text-action"
                    on:click=move |_| shown.update(|s| *s = !*s)>
                    {move || if shown.get() { "Hide" } else { "Show" }}
                    <span class="sr-only">" password"</span>
                </button>
            </span>
            {hint.map(|h| view! { <span id="password-hint" class="text-xs font-regular text-ink-3">{h}</span> })}
        </div>
    }
}

/// The message of a failed server action; the server only ever sends ones meant for people.
fn failure<T: 'static>(r: Option<Result<T, ServerFnError>>) -> Option<String> {
    r?.err().map(|e| match e {
        ServerFnError::ServerError(m) => m,
        _ => INTERNAL.to_owned(),
    })
}

/// S1's frame, shared by sign-up and sign-in: the brand, a card with a heading and lead,
/// the form, and the link to the other mode.
#[component]
fn AuthCard(
    title: &'static str,
    lead: &'static str,
    children: Children,
    switch: AnyView,
) -> impl IntoView {
    view! {
        <Title text=format!("{title} — HRMS")/>
        <main>
        <div class="flex items-center gap-2.5 px-8 py-5 font-semibold text-ink">
            <span class="logo !m-0" aria-hidden="true">"H"</span>
            "HRMS"
        </div>
        <div class="grid justify-center px-6 pt-4 pb-16 min-[900px]:pt-12">
            <div class="w-[min(420px,calc(100vw-48px))] rounded-lg border border-line bg-surface p-8">
                <h1 class="mb-1 text-xl font-semibold text-ink">{title}</h1>
                <p class="mb-6 text-ink-2">{lead}</p>
                {children()}
                <p class="mt-5 border-t border-line-2 pt-5 text-sm text-ink-2">{switch}</p>
            </div>
        </div>
        </main>
    }
}

#[component]
fn Alert(message: Signal<Option<String>>) -> impl IntoView {
    move || {
        message.get().map(|m| view! {
        <div role="alert" class="rounded-md border border-danger-line bg-danger-tint px-4 py-3 text-sm font-medium text-danger">{m}</div>
    })
    }
}

#[component]
fn Submit(pending: Signal<bool>, idle: &'static str, busy: &'static str) -> impl IntoView {
    view! {
        <button type="submit" class="btn pri mt-1 min-h-10 w-full justify-center"
            disabled=move || pending.get() aria-busy=move || pending.get().to_string()>
            {move || pending.get().then(|| view! {
                <span aria-hidden="true" class="size-3.5 animate-spin rounded-full border-2 border-white/40 border-t-white motion-reduce:animate-none"></span>
            })}
            {move || if pending.get() { busy } else { idle }}
        </button>
    }
}

#[component]
fn SignUpPage() -> impl IntoView {
    let action = ServerAction::<SignUp>::new();
    let switch =
        view! { "Already have an account? " <a class="link" href="/sign-in">"Sign in"</a> };
    view! {
        <AuthCard title="Create your account" lead="Free while you set up. No card, no sales call."
            switch=switch.into_any()>
            <ActionForm action attr:class="grid gap-4" attr:novalidate=true>
                <Alert message=Signal::derive(move || failure(action.value().get()))/>
                <Field label="First name" name="first_name" autocomplete="given-name"/>
                <Field label="Last name" name="last_name" autocomplete="family-name"/>
                <Field label="Work email" name="email" kind="email" autocomplete="email"/>
                <PasswordField autocomplete="new-password" hint="At least 12 characters. A short phrase works well"/>
                <Field label="Company name" name="company_name" autocomplete="organization"
                    hint="Shown to your team on their invites"/>
                <Submit pending=action.pending().into() idle="Create account" busy="Creating your account"/>
            </ActionForm>
        </AuthCard>
    }
}

#[component]
fn SignInPage() -> impl IntoView {
    let action = ServerAction::<SignIn>::new();
    let switch = view! { "New to HRMS? " <a class="link" href="/sign-up">"Create an account"</a> };
    view! {
        <AuthCard title="Sign in" lead="To your company's HRMS." switch=switch.into_any()>
            <ActionForm action attr:class="grid gap-4" attr:novalidate=true>
                <Alert message=Signal::derive(move || failure(action.value().get()))/>
                <Field label="Work email" name="email" kind="email" autocomplete="email"/>
                <PasswordField autocomplete="current-password"/>
                <Submit pending=action.pending().into() idle="Sign in" busy="Signing in"/>
            </ActionForm>
        </AuthCard>
    }
}

/// S4's frame: the setup steps open in the signed-in shell. The S3 checklist beside it
/// comes with #36.
#[component]
fn SetupPage() -> impl IntoView {
    let me = Resource::new(|| (), |_| signed_in());
    let company = Resource::new(|| (), |_| company_settings());
    view! {
        <Title text="Set up — HRMS"/>
        <Suspense fallback=|| ()>
            {move || Suspend::new(async move {
                match (me.await, company.await) {
                    (Ok(Some((_, hr, manager))), company) => {
                        let rail = destinations(hr, manager);
                        view! {
                            <Shell rail crumb=rail[0].0>
                                {match company {
                                    Ok(Some(c)) => view! { <CompanyStep company=c/> }.into_any(),
                                    r => {
                                        let m = failure(Some(r)).unwrap_or_else(|| INTERNAL.into());
                                        view! { <Alert message=Signal::stored(Some(m))/> }.into_any()
                                    }
                                }}
                            </Shell>
                        }.into_any()
                    }
                    _ => view! {
                        <main class="grid gap-2 p-6">
                            <a class="link" href="/sign-in">"Sign in to set up your company"</a>
                        </main>
                    }.into_any(),
                }
            })}
        </Suspense>
    }
}

const FIX_ONE: &str = "1 thing to fix before you continue. Nothing else was lost.";
const SELECT: &str = "h-(--size-input) rounded-sm border border-line-input bg-surface px-2.5 text-md \
    text-ink focus:border-action focus:outline-2 focus:outline-action aria-invalid:border-danger";
const OPTION: &str = "flex min-h-9 cursor-pointer items-center gap-2 rounded-sm border \
    border-line-input px-3 font-medium text-ink has-checked:border-action has-checked:bg-action-tint \
    has-checked:shadow-[inset_0_0_0_1px_var(--color-action)] has-focus-visible:outline-2 \
    has-focus-visible:outline-offset-2 has-focus-visible:outline-action";
const LABEL: &str = "flex flex-col gap-1.5 text-sm font-medium text-ink-2";

/// One row of radio options, each labelled with how a sample value looks in it.
#[component]
fn Options(
    legend: &'static str,
    name: &'static str,
    options: Vec<(&'static str, String)>,
    current: String,
) -> impl IntoView {
    view! {
        <fieldset>
            <legend class="mb-2 text-sm font-medium text-ink-2">{legend}</legend>
            <div class="flex flex-wrap gap-2">
                {options.into_iter().map(|(value, shown)| view! {
                    <label class=OPTION>
                        <input type="radio" name=name value=value checked=value == current
                            class="accent-action"/>
                        {shown}
                    </label>
                }).collect_view()}
            </div>
        </fieldset>
    }
}

/// S4 step 1, Company and formats (#41). Each format option shows a sample in that format,
/// through the same helpers every screen uses.
#[component]
fn CompanyStep(company: (String, String, String, String, i32)) -> impl IntoView {
    let (name, currency, date_format, number_format, retention) = company;
    let action = ServerAction::<SaveCompany>::new();
    let problem = Signal::derive(move || failure(action.value().get()));
    let bad = move |field: &'static str| move || problem.get().as_deref() == Some(field);
    let alert = Signal::derive(move || {
        problem.get().map(|m| match m.as_str() {
            "name" | "currency" | "date_format" | "number_format" | "retention_months" => {
                FIX_ONE.to_owned()
            }
            _ => m,
        })
    });
    let mut periods: Vec<(i32, String)> = [
        (84, "7 years"),
        (72, "6 years"),
        (60, "5 years"),
        (36, "3 years"),
    ]
    .map(|(m, s)| (m, s.to_owned()))
    .into();
    if !periods.iter().any(|(m, _)| *m == retention) {
        periods.push((retention, format!("{retention} months")));
    }
    let dates = format::DATE_FORMATS
        .map(|(f, _)| (f, format::date("2025-11-22", f)))
        .into();
    let numbers = format::NUMBER_FORMATS
        .map(|(f, ..)| (f, format::number("4850.00", f)))
        .into();
    view! {
        <ActionForm action attr:class="max-w-190 rounded-lg border border-line bg-surface" attr:novalidate=true>
            <div class="border-b border-line px-6 py-5">
                <div class="text-sm text-ink-3">"Step 1 of 5 · about 2 minutes"</div>
                <h1 class="mt-0.5 text-xl font-semibold text-ink">"Company and formats"</h1>
                <p class="mt-1 text-ink-2">
                    "These defaults suit most companies. You can change them later in Settings."
                </p>
            </div>
            <div class="grid gap-5 px-6 pt-5 pb-6">
                <Alert message=alert/>
                <div class="grid gap-x-10 gap-y-5 min-[1100px]:grid-cols-2">
                    <label class=LABEL>
                        "Company name"
                        <input class=INPUT name="name" value=name autocomplete="organization" required
                            aria-invalid=move || bad("name")().then_some("true")
                            aria-describedby=move || bad("name")().then_some("name-error")/>
                        {move || bad("name")().then(|| view! {
                            <span id="name-error" class="text-xs font-medium text-danger">"Enter your company's name"</span>
                        })}
                    </label>
                    <label class=LABEL>
                        "Currency"
                        <select class=SELECT name="currency" aria-describedby="currency-hint">
                            {format::CURRENCIES.map(|(code, label)| view! {
                                <option value=code selected=code == currency>{format!("{code}, {label}")}</option>
                            }).collect_view()}
                        </select>
                        <span id="currency-hint" class="text-xs font-regular text-ink-3">"Used for pay and the payroll export"</span>
                    </label>
                </div>
                <Options legend="Dates" name="date_format" options=dates current=date_format/>
                <Options legend="Numbers" name="number_format" options=numbers current=number_format/>
                <label class=LABEL>
                    "Keep records of people who leave for"
                    <select class=SELECT.to_owned() + " max-w-60" name="retention_months"
                        aria-invalid=move || bad("retention_months")().then_some("true")
                        aria-describedby="retention-hint">
                        {periods.into_iter().map(|(m, label)| view! {
                            <option value=m selected=m == retention>{label}</option>
                        }).collect_view()}
                    </select>
                    <span id="retention-hint" class=move || if bad("retention_months")() {
                        "text-xs font-medium text-danger"
                    } else {
                        "text-xs font-regular text-ink-3"
                    }>
                        {move || if bad("retention_months")() {
                            "Choose how long to keep records. You can change it later in Settings"
                        } else {
                            "Then the record is deleted. You get a reminder in your inbox 30 days before"
                        }}
                    </span>
                </label>
            </div>
            <div class="flex flex-wrap items-center gap-2 border-t border-line px-6 py-4">
                <span class="mr-auto text-sm text-ink-2">"Saved as you go. Stop any time"</span>
                // shortcut: skip goes to the inbox until #37 adds the next step
                <a class="btn" href="/">"Skip for now"</a>
                <button type="submit" class="btn pri" disabled=move || action.pending().get()
                    aria-busy=move || action.pending().get().to_string()>
                    {move || if action.pending().get() { "Saving" } else { "Save & continue" }}
                </button>
            </div>
        </ActionForm>
    }
}
