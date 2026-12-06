#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
//! design-system §13: motion is functional only. Transitions take their duration from the motion
//! tokens and never animate size or position; a new keyframe animation is added to ALLOWED on purpose.

/// §13's allowed animations: skeleton shimmer, the homepage's new-entry highlight, the pending spinner.
const ALLOWED: [&str; 3] = ["sk", "home-in", "spin"];
const LAYOUT: [&str; 9] = [
    "width", "height", "top", "left", "right", "bottom", "margin", "padding", "inset",
];

/// Every `transition:` or `animation:` declaration in `css` that breaks the rules.
fn problems(css: &str) -> Vec<String> {
    let mut out = Vec::new();
    for prop in ["transition:", "animation:"] {
        for (at, _) in css.match_indices(prop) {
            let rest = &css[at + prop.len()..];
            let value = rest[..rest.find([';', '}']).unwrap_or(rest.len())].trim();
            if value.starts_with("none") {
                continue;
            }
            let bad = if prop == "animation:" {
                !ALLOWED
                    .iter()
                    .any(|a| value.split_whitespace().next() == Some(a))
            } else {
                value.split(',').any(|part| {
                    let p = part.trim();
                    !p.contains("var(--motion-")
                        || LAYOUT
                            .iter()
                            .any(|l| p.split_whitespace().next().is_some_and(|w| w.contains(l)))
                })
            };
            if bad {
                out.push(format!("{prop}{value}"));
            }
        }
    }
    out
}

#[test]
fn the_rules_catch_what_they_should() {
    assert!(problems(".a{transition:opacity var(--motion-fast) var(--ease-out)}").is_empty());
    assert!(problems(".a{transition:none!important;animation:sk 1.4s linear infinite}").is_empty());
    assert_eq!(problems(".a{transition:opacity .3s}").len(), 1);
    assert_eq!(
        problems(".a{transition:height var(--motion-base)}").len(),
        1
    );
    assert_eq!(problems(".a{animation:bounce 1s}").len(), 1);
}

#[test]
fn shipped_css_follows_the_motion_rules() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let mut files: Vec<String> = std::fs::read_dir(format!("{root}/style"))
        .unwrap()
        .map(|e| e.unwrap().path().display().to_string())
        .filter(|p| p.ends_with(".css"))
        .collect();
    // the prototype files style/tailwind.css imports into the app
    files.extend(["designs/shell.css", "designs/phone.css"].map(|f| format!("{root}/{f}")));
    let found: Vec<String> = files
        .iter()
        .flat_map(|f| {
            problems(&std::fs::read_to_string(f).unwrap())
                .into_iter()
                .map(move |p| format!("{f}: {p}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "motion outside design-system §13:\n{}",
        found.join("\n")
    );
}

#[test]
fn components_use_only_the_allowed_tailwind_animations() {
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    for entry in std::fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for (at, _) in text.match_indices("animate-") {
            let name: String = text[at + 8..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            assert!(
                name == "none" || ALLOWED.contains(&name.as_str()),
                "{}: animate-{name} is not in §13",
                path.display()
            );
        }
    }
}
