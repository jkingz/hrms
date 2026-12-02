//! The Employee phone app (M4, design-system §11, `designs/phone.css`): the bottom tab bar and
//! E1 Home (#105). Complete without JavaScript.

use crate::{Alert, Destination, INTERNAL, failure};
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
