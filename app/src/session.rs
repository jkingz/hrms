//! #125 (design-system §13), for signed-in pages: the unsaved-changes guard, drafts kept on this
//! device through a sign-in, and the session-timeout warning. It starts once the page hydrates;
//! before that the page is seconds old, so nothing is unsaved and no session is near its end.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// Seconds before the session ends that the warning shows.
const WARN: i64 = 120;

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Left {
    pub seconds: i64,
}

/// Seconds left in this session, 0 once it is over. Asking doesn't extend it.
#[server(prefix = "/api", endpoint = "session/left")]
pub async fn session_left() -> Result<Left, ServerFnError> {
    let pool = expect_context::<sqlx::PgPool>();
    let cookies = crate::auth::request_cookies().await;
    let seconds = crate::auth::session_left(&pool, cookies.as_deref())
        .await
        .map_err(|e| crate::internal("session left", e))?;
    Ok(Left {
        seconds: seconds.unwrap_or(0),
    })
}

/// Stay signed in: moves the idle expiry, as any page use does. False once the session is over.
#[server(prefix = "/api", endpoint = "session/keep")]
pub async fn keep_session() -> Result<bool, ServerFnError> {
    let pool = expect_context::<sqlx::PgPool>();
    let cookies = crate::auth::request_cookies().await;
    crate::auth::session(&pool, cookies.as_deref())
        .await
        .map(|s| s.is_some())
        .map_err(|e| crate::internal("keep session", e))
}

/// The "Still there?" dialog, and the listeners behind the guard and the drafts.
#[component]
pub fn SessionGuard() -> impl IntoView {
    // seconds left while the warning is up
    let left = RwSignal::new(None::<i64>);
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let seen = StoredValue::new(false); // an ended session before we've seen one is a signed-out page
    let path = leptos_router::hooks::use_location().pathname;

    let ask = move || {
        leptos::task::spawn_local(async move {
            let Ok(Left { seconds }) = session_left().await else {
                return; // offline: ask again next time
            };
            if seconds <= 0 {
                if seen.get_value() {
                    expired();
                }
                return;
            }
            seen.set_value(true);
            left.set((seconds <= WARN).then_some(seconds));
        });
    };
    let stay = move |_| {
        leptos::task::spawn_local(async move {
            match keep_session().await {
                Ok(true) => {
                    left.set(None);
                    ask();
                }
                Ok(false) => expired(),
                Err(_) => {} // offline: leave the dialog up, the person can try again
            }
        });
    };

    Effect::new(move || {
        let Some(d) = dialog.get() else { return };
        match (left.get().is_some(), d.open()) {
            (true, false) => _ = d.show_modal(),
            (false, true) => d.close(),
            _ => {}
        }
    });
    // effects run only in the browser, once hydrated
    Effect::new(move || {
        #[cfg(feature = "hydrate")]
        browser::listen(path);
        #[cfg(not(feature = "hydrate"))]
        let _ = path;
        ask();
        let poll = set_interval_with_handle(ask, std::time::Duration::from_secs(30)).ok();
        let tick = set_interval_with_handle(
            move || match left.get_untracked() {
                Some(s) if s <= 1 => expired(),
                Some(s) => left.set(Some(s - 1)),
                None => {}
            },
            std::time::Duration::from_secs(1),
        )
        .ok();
        on_cleanup(move || {
            if let Some(h) = poll {
                h.clear();
            }
            if let Some(h) = tick {
                h.clear();
            }
        });
    });
    let message = move || {
        let s = left.get().unwrap_or(0);
        format!(
            "You'll be signed out in {}:{:02}. Anything you haven't saved is kept on this device while you sign back in.",
            s / 60,
            s % 60
        )
    };
    view! {
        <dialog class="session-dialog" aria-labelledby="session-title" node_ref=dialog>
            <h2 id="session-title">"Still there?"</h2>
            <p>{message}</p>
            <button type="button" class="btn pri" on:click=stay>"Stay signed in"</button>
        </dialog>
    }
}

/// Keeps what was typed, then goes to sign-in.
fn expired() {
    #[cfg(feature = "hydrate")]
    {
        browser::save_drafts();
        browser::clear(); // or the unsaved-changes guard would hold the sign-in page back
        _ = window().location().assign("/sign-in");
    }
}

#[cfg(feature = "hydrate")]
mod browser {
    use leptos::prelude::*;
    use leptos::wasm_bindgen::{JsCast, closure::Closure};
    use std::collections::BTreeMap;
    use web_sys::{Element, Event, EventInit, HtmlInputElement, HtmlTextAreaElement};

    const KEY: &str = "draft:";
    const DIRTY: &str = "data-dirty";
    // shortcut: a name list, not a data model; drafts hold plain text fields only, and never pay or ID values.
    const SENSITIVE: [&str; 14] = [
        "bank", "iban", "account", "routing", "tax", "ssn", "national", "passport", "salary",
        "pay", "ident", "secret", "token", "otp",
    ];
    const TEXT: [&str; 7] = ["text", "date", "number", "email", "tel", "search", "url"];

    /// Forms in the page, keyed by their place in it, each as (field name, value).
    type Drafts = BTreeMap<u32, BTreeMap<String, String>>;

    /// The posted form an event happened in.
    fn form_of(e: &Event) -> Option<Element> {
        let el: Element = e.target()?.dyn_into().ok()?;
        let f = el.closest("form").ok()??;
        f.get_attribute("method")
            .is_some_and(|m| m.eq_ignore_ascii_case("post"))
            .then_some(f)
    }

    fn unsaved() -> bool {
        document()
            .query_selector("form[data-dirty]")
            .ok()
            .flatten()
            .is_some()
    }

    pub fn clear() {
        while let Some(f) = document().query_selector("form[data-dirty]").ok().flatten() {
            _ = f.remove_attribute(DIRTY);
        }
    }

    pub fn listen(path: Memo<String>) {
        let on = |name: &str, f: fn(&Event)| {
            window_event_listener_untyped(name, move |e| f(&e));
        };
        on("input", |e| {
            form_of(e).map(|f| f.set_attribute(DIRTY, ""));
        });
        on("submit", |e| {
            form_of(e).map(|f| f.remove_attribute(DIRTY));
        });
        on("reset", |e| {
            form_of(e).map(|f| f.remove_attribute(DIRTY));
        });
        window_event_listener(leptos::ev::beforeunload, |e| {
            if unsaved() {
                e.prevent_default();
                e.set_return_value("");
            }
        });
        // in-app links don't fire beforeunload, and the router takes them on `window`, so this
        // listens first, on `document` while capturing.
        // shortcut: window.confirm and not the Back button, a dialog later.
        let guard = Closure::<dyn Fn(web_sys::MouseEvent)>::new(|e: web_sys::MouseEvent| {
            let Some(a) = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|el| el.closest("a[href]").ok().flatten())
            else {
                return;
            };
            if !unsaved()
                || e.default_prevented()
                || e.button() != 0
                || e.meta_key()
                || e.ctrl_key()
                || e.shift_key()
            {
                return;
            }
            let href = a.get_attribute("href").unwrap_or_default();
            let outside = a.get_attribute("target").as_deref() == Some("_blank")
                || a.has_attribute("download")
                || !(href.starts_with('/') && !href.starts_with("//"));
            if outside {
                return;
            }
            let leave = window()
                .confirm_with_message("You have changes that aren't saved. Leave this page?")
                .unwrap_or(true);
            if leave {
                clear();
            } else {
                e.prevent_default();
                e.stop_propagation();
            }
        });
        _ = document().add_event_listener_with_callback_and_bool(
            "click",
            guard.as_ref().unchecked_ref(),
            true,
        );
        guard.forget(); // for the life of the page, like the listeners above
        restore(location_path(), 20);
        Effect::new(move |was: Option<String>| {
            let now = path.get();
            if was.is_some_and(|w| w != now) {
                restore(now.clone(), 20);
            }
            now
        });
    }

    fn location_path() -> String {
        window().location().pathname().unwrap_or_default()
    }

    fn fields(f: &Element) -> Vec<Element> {
        let Ok(list) = f.query_selector_all("input, textarea") else {
            return Vec::new();
        };
        (0..list.length())
            .filter_map(|i| list.item(i)?.dyn_into().ok())
            .collect()
    }

    fn value(el: &Element) -> Option<(String, String)> {
        let name = el.get_attribute("name")?;
        let value = if let Some(t) = el.dyn_ref::<HtmlTextAreaElement>() {
            t.value()
        } else {
            let i = el.dyn_ref::<HtmlInputElement>()?;
            if !TEXT.contains(&i.type_().as_str()) {
                return None;
            }
            i.value()
        };
        let lower = name.to_lowercase();
        let ok = !value.is_empty() && !SENSITIVE.iter().any(|s| lower.contains(s));
        ok.then_some((name, value))
    }

    /// Kept in this tab only, for 12 hours, so they survive signing back in.
    pub fn save_drafts() {
        let Ok(Some(store)) = window().session_storage() else {
            return;
        };
        let forms = document().forms();
        let mut drafts = Drafts::new();
        for i in 0..forms.length() {
            let Some(f) = forms.item(i) else { continue };
            if !f.has_attribute(DIRTY)
                || f.query_selector("input[type=password]")
                    .ok()
                    .flatten()
                    .is_some()
            {
                continue;
            }
            let kept: BTreeMap<_, _> = fields(&f).iter().filter_map(value).collect();
            if !kept.is_empty() {
                drafts.insert(i, kept);
            }
        }
        if drafts.is_empty() {
            return;
        }
        let at = js_now();
        if let Ok(json) = leptos::serde_json::to_string(&(at, drafts)) {
            _ = store.set_item(&format!("{KEY}{}", location_path()), &json);
        }
    }

    fn js_now() -> f64 {
        leptos::web_sys::js_sys::Date::now()
    }

    /// Puts a draft back once the page's forms exist: the page streams in, so it tries again.
    fn restore(path: String, tries: u8) {
        let Ok(Some(store)) = window().session_storage() else {
            return;
        };
        let key = format!("{KEY}{path}");
        let Ok(Some(raw)) = store.get_item(&key) else {
            return;
        };
        let Ok((at, drafts)) = leptos::serde_json::from_str::<(f64, Drafts)>(&raw) else {
            _ = store.remove_item(&key);
            return;
        };
        if js_now() - at > 12.0 * 3600.0 * 1000.0 {
            _ = store.remove_item(&key);
            return;
        }
        let forms = document().forms();
        let mut left = 0;
        for (i, kept) in &drafts {
            let Some(f) = forms.item(*i) else {
                left += 1;
                continue;
            };
            for el in fields(&f) {
                let Some(v) = el.get_attribute("name").and_then(|n| kept.get(&n)) else {
                    continue;
                };
                let set = if let Some(t) = el.dyn_ref::<HtmlTextAreaElement>() {
                    (Ok(t.value()) == t.default_value())
                        .then(|| t.set_value(v))
                        .is_some()
                } else if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
                    (input.value() == input.default_value())
                        .then(|| input.set_value(v))
                        .is_some()
                } else {
                    false
                };
                if set {
                    let init = EventInit::new();
                    init.set_bubbles(true);
                    if let Ok(e) = Event::new_with_event_init_dict("input", &init) {
                        _ = el.dispatch_event(&e);
                    }
                }
            }
        }
        if left > 0 && tries > 0 {
            set_timeout(
                move || restore(path, tries - 1),
                std::time::Duration::from_millis(500),
            );
        } else {
            _ = store.remove_item(&key);
        }
    }
}
