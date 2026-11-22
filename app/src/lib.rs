#[cfg(feature = "ssr")]
pub mod auth;
#[cfg(feature = "ssr")]
pub mod authorize;
#[cfg(feature = "ssr")]
pub mod db;

use leptos::form::ActionForm;
use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    StaticSegment,
    components::{Route, Router, Routes},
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
            <main>
                <Routes fallback=|| "Page not found.".into_view()>
                    <Route path=StaticSegment("") view=HomePage/>
                    <Route path=StaticSegment("sign-up") view=SignUpPage/>
                </Routes>
            </main>
        </Router>
    }
}

#[cfg(feature = "ssr")]
const TAKEN: &str =
    "We couldn't create an account with these details. If you already have one, sign in instead.";
const INTERNAL: &str = "Something went wrong on our side. Try again in a minute.";

/// The Company's name when this request has a live session.
#[server]
pub async fn signed_in_company() -> Result<Option<String>, ServerFnError> {
    auth::in_session(async |c| {
        sqlx::query_scalar("select name from company")
            .fetch_one(c)
            .await
    })
    .await
    .map_err(|e| {
        tracing::error!("session: {e}");
        ServerFnError::new(INTERNAL)
    })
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
            expect_context::<leptos_axum::ResponseOptions>().append_header(
                axum::http::header::SET_COOKIE,
                axum::http::HeaderValue::from_str(&cookie).expect("ascii"),
            );
            leptos_axum::redirect("/");
            Ok(())
        }
        Err(SignUpError::Invalid(m)) => Err(ServerFnError::new(m)),
        Err(SignUpError::Taken) => Err(ServerFnError::new(TAKEN)),
        Err(SignUpError::Internal) => Err(ServerFnError::new(INTERNAL)),
    }
}

#[component]
fn HomePage() -> impl IntoView {
    let company = Resource::new(|| (), |_| signed_in_company());
    view! {
        <div class="p-6">
            <Suspense fallback=|| ()>
                {move || Suspend::new(async move {
                    match company.await {
                        Ok(Some(name)) => view! {
                            <h1 class="text-xl font-semibold text-ink">{name}</h1>
                            <p class="text-ink-2">"You're signed in as its HR admin."</p>
                        }.into_any(),
                        _ => view! {
                            <h1 class="text-xl font-semibold text-ink">"HRMS"</h1>
                            <a class="link" href="/sign-up">"Create an account"</a>
                        }.into_any(),
                    }
                })}
            </Suspense>
        </div>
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

#[component]
fn SignUpPage() -> impl IntoView {
    let action = ServerAction::<SignUp>::new();
    let pending = action.pending();
    let shown = RwSignal::new(false);
    let error = move || {
        action.value().get().and_then(Result::err).map(|e| match e {
            ServerFnError::ServerError(m) => m,
            _ => INTERNAL.to_owned(),
        })
    };
    view! {
        <Title text="Create your account — HRMS"/>
        <div class="flex items-center gap-2.5 px-8 py-5 font-semibold text-ink">
            <span class="logo !m-0" aria-hidden="true">"H"</span>
            "HRMS"
        </div>
        <div class="grid justify-center px-6 pt-4 pb-16 min-[900px]:pt-12">
            <div class="w-[min(420px,calc(100vw-48px))] rounded-lg border border-line bg-surface p-8">
                <h1 class="mb-1 text-xl font-semibold text-ink">"Create your account"</h1>
                <p class="mb-6 text-ink-2">"Free while you set up. No card, no sales call."</p>
                <ActionForm action attr:class="grid gap-4" attr:novalidate=true>
                    {move || error().map(|m| view! {
                        <div role="alert" class="rounded-md border border-danger-line bg-danger-tint px-4 py-3 text-sm font-medium text-danger">{m}</div>
                    })}
                    <Field label="First name" name="first_name" autocomplete="given-name"/>
                    <Field label="Last name" name="last_name" autocomplete="family-name"/>
                    <Field label="Work email" name="email" kind="email" autocomplete="email"/>
                    <div class="flex flex-col gap-1.5 text-sm font-medium text-ink-2">
                        <label for="password">"Password"</label>
                        <span class="relative">
                            <input id="password" class=INPUT.to_owned() + " pr-16" name="password" required
                                type=move || if shown.get() { "text" } else { "password" }
                                autocomplete="new-password" aria-describedby="password-hint"/>
                            <button type="button" aria-pressed=move || shown.get().to_string()
                                class="absolute top-1 right-1 h-7 rounded-xs px-2 text-sm font-medium text-action"
                                on:click=move |_| shown.update(|s| *s = !*s)>
                                {move || if shown.get() { "Hide" } else { "Show" }}
                                <span class="sr-only">" password"</span>
                            </button>
                        </span>
                        <span id="password-hint" class="text-xs font-regular text-ink-3">"At least 12 characters. A short phrase works well"</span>
                    </div>
                    <Field label="Company name" name="company_name" autocomplete="organization"
                        hint="Shown to your team on their invites"/>
                    <button type="submit" class="btn pri mt-1 min-h-10 w-full justify-center"
                        disabled=move || pending.get() aria-busy=move || pending.get().to_string()>
                        {move || pending.get().then(|| view! {
                            <span aria-hidden="true" class="size-3.5 animate-spin rounded-full border-2 border-white/40 border-t-white motion-reduce:animate-none"></span>
                        })}
                        {move || if pending.get() { "Creating your account" } else { "Create account" }}
                    </button>
                </ActionForm>
            </div>
        </div>
    }
}
