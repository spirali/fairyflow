//! Core keeps the built-in themes' foreground colors, which plain-text code is drawn in by
//! default and which the schema 6 migration bakes in (feature 015). They must match syntect.

use ff2_core::model::{THEMES, theme_foreground};

#[test]
fn core_theme_foregrounds_match_syntect() {
    let set = syntect::highlighting::ThemeSet::load_defaults();
    let mut names: Vec<&str> = set.themes.keys().map(String::as_str).collect();
    names.sort_unstable();
    let mut listed = THEMES.to_vec();
    listed.sort_unstable();
    assert_eq!(names, listed, "core lists every built-in theme");
    for (name, theme) in &set.themes {
        let c = theme
            .settings
            .foreground
            .expect("built-in themes have a foreground");
        assert_eq!(
            theme_foreground(name).rgba8(),
            [c.r, c.g, c.b, c.a],
            "{name}"
        );
    }
}
