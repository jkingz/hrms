//! Keyboard shortcuts and the command palette (#128, design-system §6), for signed-in pages.
//! Tab shows the `kbd` hints; Ctrl K or ⌘ K (and `/`) opens the palette, `?` the shortcuts
//! list, E the first Edit, A Approve. Single keys are off while typing or with a dialog open.
//! shortcut: needs JavaScript, as the top bar's Find and ? buttons do; they're inert before hydration.

use crate::Destination;
use leptos::prelude::*;

/// What the palette offers besides the rail: (label, href), by who may use it.
const HR_ACTIONS: [(&str, &str); 2] = [
    ("Add employee", "/people/new"),
    ("Import people", "/people/import"),
];
const ACTIONS: [(&str, &str); 1] = [("Request leave", "/leave/request")];

/// The entries matching `query` (any case, anywhere in the label): pages, actions, then people.
fn matching(
    links: &[Destination],
    hr: bool,
    people: &[(String, String)],
    query: &str,
) -> Vec<(String, &'static str, String)> {
    let q = query.trim().to_lowercase();
    let pages = links
        .iter()
        .map(|(l, h, _)| ((*l).to_owned(), "Page", (*h).to_owned()));
    let actions = HR_ACTIONS
        .iter()
        .filter(|_| hr)
        .chain(&ACTIONS)
        .map(|(l, h)| ((*l).to_owned(), "Action", (*h).to_owned()));
    let people = people
        .iter()
        .map(|(name, id)| (name.clone(), "Person", format!("/people/{id}")));
    pages
        .chain(actions)
        .chain(people)
        .filter(|(l, ..)| l.to_lowercase().contains(&q))
        .collect()
}

/// The top bar's Find and ? buttons, which open what `Keys` holds.
#[component]
pub fn KeysButtons(palette: RwSignal<bool>, help: RwSignal<bool>) -> impl IntoView {
    view! {
        <button type="button" class="search max-md:hidden" on:click=move |_| palette.set(true)>
            "Find a person or page"<kbd class="ml-auto">"/"</kbd>
        </button>
        <button type="button" class="help max-md:hidden" aria-label="Keyboard shortcuts" on:click=move |_| help.set(true)>"?"</button>
    }
}

/// The palette and the shortcuts list, and the listener behind both.
#[component]
pub fn Keys(
    links: &'static [Destination],
    hr: bool,
    manager: bool,
    palette: RwSignal<bool>,
    help: RwSignal<bool>,
) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let active = RwSignal::new(0usize);
    // fetched the first time the palette opens; only HR and Managers have people to find
    let people = RwSignal::new(None::<Vec<(String, String)>>);
    let items = Memo::new(move |_| {
        people.with(|p| matching(links, hr, p.as_deref().unwrap_or_default(), &query.get()))
    });
    let palette_ref = NodeRef::<leptos::html::Dialog>::new();
    let help_ref = NodeRef::<leptos::html::Dialog>::new();
    let input = NodeRef::<leptos::html::Input>::new();
    let navigate = leptos_router::hooks::use_navigate();
    let go = move |href: String| {
        palette.set(false);
        navigate(&href, Default::default());
    };

    Effect::new(move || {
        let Some(d) = palette_ref.get() else { return };
        match (palette.get(), d.open()) {
            (true, false) => {
                query.set(String::new());
                active.set(0);
                _ = d.show_modal();
                if let Some(i) = input.get_untracked() {
                    _ = i.focus();
                }
                if (hr || manager) && people.get_untracked().is_none() {
                    leptos::task::spawn_local(async move {
                        let found = crate::people().await.unwrap_or_default();
                        people.set(Some(
                            found
                                .into_iter()
                                .filter(|p| p.6 != "archived")
                                .map(|p| (p.1, p.0))
                                .collect(),
                        ));
                    });
                }
            }
            (false, true) => d.close(),
            _ => {}
        }
    });
    Effect::new(move || {
        let Some(d) = help_ref.get() else { return };
        match (help.get(), d.open()) {
            (true, false) => _ = d.show_modal(),
            (false, true) => d.close(),
            _ => {}
        }
    });
    // effects run only in the browser, once hydrated
    Effect::new(move || {
        #[cfg(feature = "hydrate")]
        browser::listen(palette, help);
    });

    let go_key = go.clone();
    let on_key = move |e: leptos::ev::KeyboardEvent| {
        let n = items.with_untracked(Vec::len);
        match e.key().as_str() {
            "ArrowDown" if n > 0 => {
                e.prevent_default();
                active.update(|a| *a = (*a + 1) % n);
            }
            "ArrowUp" if n > 0 => {
                e.prevent_default();
                active.update(|a| *a = (*a + n - 1) % n);
            }
            "Enter" => {
                e.prevent_default();
                if let Some((.., href)) =
                    items.with_untracked(|i| i.get(active.get_untracked()).cloned())
                {
                    go_key(href);
                }
            }
            _ => {}
        }
    };
    let list = move || {
        let go = go.clone();
        items.get().into_iter().enumerate().map(move |(i, (label, kind, href))| {
            let go = go.clone();
            view! {
                <li id=format!("palette-{i}") role="option" aria-selected=move || (active.get() == i).to_string()
                    on:click=move |_| go(href.clone())>
                    {label}<span class="meta">{kind}</span>
                </li>
            }
        }).collect_view()
    };
    view! {
        <dialog class="session-dialog palette" aria-label="Find a person or page" node_ref=palette_ref
            on:close=move |_| palette.set(false)>
            <input node_ref=input class=crate::INPUT type="text" role="combobox" autocomplete="off"
                aria-label="Find a person or page" placeholder="Find a person or page"
                aria-expanded="true" aria-controls="palette-list" aria-autocomplete="list"
                aria-activedescendant=move || (!items.with(Vec::is_empty)).then(|| format!("palette-{}", active.get()))
                prop:value=move || query.get()
                on:input=move |e| { query.set(event_target_value(&e)); active.set(0); }
                on:keydown=on_key/>
            <ul id="palette-list" role="listbox" aria-label="Results">{list}</ul>
            {move || items.with(Vec::is_empty).then(|| view! {
                <p class="meta">{format!("Nothing matches \"{}\".", query.get().trim())}</p>
            })}
        </dialog>
        <dialog class="session-dialog keys" aria-labelledby="keys-h" node_ref=help_ref
            on:close=move |_| help.set(false)>
            <h2 id="keys-h">"Keyboard shortcuts"</h2>
            <dl>
                <dt><kbd>"Ctrl K"</kbd>" "<kbd>"⌘ K"</kbd></dt><dd>"Open the command palette"</dd>
                <dt><kbd>"/"</kbd></dt><dd>"Find a person or page"</dd>
                <dt><kbd>"E"</kbd></dt><dd>"Edit the first section"</dd>
                <dt><kbd>"A"</kbd></dt><dd>"Approve"</dd>
                <dt><kbd>"?"</kbd></dt><dd>"Show these shortcuts"</dd>
                <dt><kbd>"Esc"</kbd></dt><dd>"Close a dialog"</dd>
            </dl>
            <p>"Shortcuts are off while you type in a field."</p>
            <form method="dialog"><button class="btn">"Close"</button></form>
        </dialog>
    }
}

#[cfg(feature = "hydrate")]
mod browser {
    use leptos::prelude::*;
    use leptos::wasm_bindgen::JsCast;
    use web_sys::{Element, HtmlElement};

    pub fn listen(palette: RwSignal<bool>, help: RwSignal<bool>) {
        let h = window_event_listener(leptos::ev::keydown, move |e| {
            let key = e.key();
            if key == "Tab" {
                if let Some(b) = document().body() {
                    _ = b.class_list().add_1("kb");
                }
                return;
            }
            let modifier = e.ctrl_key() || e.meta_key();
            if modifier && key.eq_ignore_ascii_case("k") {
                e.prevent_default();
                palette.set(true);
                return;
            }
            if modifier || e.alt_key() || e.default_prevented() {
                return;
            }
            let typing = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|el| {
                    el.closest("input, textarea, select, [contenteditable]")
                        .ok()
                        .flatten()
                })
                .is_some();
            let dialog = document()
                .query_selector("dialog[open]")
                .ok()
                .flatten()
                .is_some();
            if typing || dialog {
                return;
            }
            match key.as_str() {
                "/" => {
                    e.prevent_default();
                    palette.set(true);
                }
                "?" => help.set(true),
                "e" | "E" => click(|b| b.matches(".btn.edit").unwrap_or(false)),
                "a" | "A" => click(|b| {
                    b.text_content()
                        .is_some_and(|t| t.trim().starts_with("Approve"))
                }),
                _ => {}
            }
        });
        on_cleanup(move || h.remove());
    }

    /// Clicks the first visible link or button that `pick` accepts.
    fn click(pick: impl Fn(&HtmlElement) -> bool) {
        let Ok(all) = document().query_selector_all("a.btn, button.btn") else {
            return;
        };
        let found = (0..all.length())
            .filter_map(|i| all.item(i)?.dyn_into::<HtmlElement>().ok())
            .find(|b| b.offset_parent().is_some() && pick(b));
        if let Some(b) = found {
            b.click();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINKS: &[Destination] = &[("Inbox", "/", ""), ("People", "/people", "")];

    #[test]
    fn matches_any_case_anywhere_with_people_last() {
        let people = vec![("Ruth Alvarez".to_owned(), "r1".to_owned())];
        let hits = matching(LINKS, true, &people, "  pEo ");
        let labels: Vec<_> = hits.iter().map(|(l, k, _)| (l.as_str(), *k)).collect();
        assert_eq!(labels, [("People", "Page"), ("Import people", "Action")]);
        assert_eq!(matching(LINKS, true, &people, "ruth")[0].2, "/people/r1");
    }

    #[test]
    fn hr_actions_only_for_hr() {
        assert!(matching(LINKS, false, &[], "add").is_empty());
        assert_eq!(matching(LINKS, false, &[], "").len(), 3);
    }
}
