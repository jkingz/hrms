#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test fails loudly where it went wrong"
)]
//! style/theme.css is generated from designs/tokens.css, the single source of the design tokens.
//! This test writes it whenever it is out of date, then fails once so the new file gets committed.

const HEADER: &str = "/* Generated from designs/tokens.css by app/tests/theme_sync.rs (`cargo nextest run`). Do not edit. */\n";

fn theme_from(tokens: &str) -> String {
    let start = tokens.find(":root{").expect(":root{ in tokens.css") + ":root{".len();
    let end = tokens.rfind('}').expect("closing } in tokens.css");
    format!("{HEADER}@theme static {{{}}}\n", &tokens[start..end])
}

#[test]
fn theme_is_generated_from_design_tokens() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let tokens = std::fs::read_to_string(format!("{root}/designs/tokens.css")).unwrap();
    let path = format!("{root}/style/theme.css");
    let want = theme_from(&tokens);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(want.as_str()) {
        std::fs::write(&path, &want).unwrap();
        panic!("style/theme.css was out of date and has been regenerated; rerun and commit it");
    }
}
