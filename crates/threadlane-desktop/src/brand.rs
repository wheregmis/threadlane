//! Threadlane's own look on top of the kit's default theme: an indigo accent
//! for the one primary action on a screen, a warm rail, status hues that
//! read the same in light and dark, and one typeface on every platform.
//!
//! The typeface is Atkinson Hyperlegible Next, with its Mono sibling for task
//! ids, commands and hashes. It was drawn so that look-alike characters stay
//! apart (0 and O, 1, l and I), which is most of what this app shows: T-0010,
//! D-0001, `6c458cf0`. Both are under the SIL Open Font License, in
//! `resources/fonts/OFL.txt`.

use std::borrow::Cow;
use std::rc::Rc;

use gpui_kit::App;
use gpui_kit::component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};

const LIGHT_NAME: &str = "Threadlane Light";
const DARK_NAME: &str = "Threadlane Dark";

/// The interface family, as its font files name it.
pub(crate) const SANS: &str = "Atkinson Hyperlegible Next";
/// The family for ids, commands, paths and hashes.
pub(crate) const MONO: &str = "Atkinson Hyperlegible Mono";

/// The static cuts the app draws with: the weights its type scale names, an
/// italic for prose, and the mono weights for code and ids.
const FONTS: &[&[u8]] = &[
    include_bytes!("../resources/fonts/AtkinsonHyperlegibleNext-Regular.ttf"),
    include_bytes!("../resources/fonts/AtkinsonHyperlegibleNext-Italic.ttf"),
    include_bytes!("../resources/fonts/AtkinsonHyperlegibleNext-Medium.ttf"),
    include_bytes!("../resources/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf"),
    include_bytes!("../resources/fonts/AtkinsonHyperlegibleNext-Bold.ttf"),
    include_bytes!("../resources/fonts/AtkinsonHyperlegibleMono-Regular.ttf"),
    include_bytes!("../resources/fonts/AtkinsonHyperlegibleMono-SemiBold.ttf"),
];

/// Colors the light theme changes, as theme-file keys.
const LIGHT: &[(&str, &str)] = &[
    ("primary.background", "#4338ca"),
    ("primary.hover.background", "#3730a3"),
    ("primary.active.background", "#312e81"),
    ("primary.foreground", "#ffffff"),
    ("progress_bar.background", "#4338ca"),
    ("slider.bar.background", "#4338ca"),
    ("ring", "#6366f1"),
    ("link.foreground", "#4338ca"),
    ("link.hover.foreground", "#312e81"),
    ("link.active.foreground", "#312e81"),
    ("muted.foreground", "#57534e"),
    // Cards are white and framed by their border; grey fills mean "quiet".
    ("group_box.background", "#ffffff"),
    ("sidebar.background", "#fafaf9"),
    ("sidebar.border", "#e7e5e4"),
    ("sidebar.accent.background", "#eef0ff"),
    ("sidebar.accent.foreground", "#312e81"),
    ("sidebar.primary.background", "#4338ca"),
    ("sidebar.primary.foreground", "#ffffff"),
    ("list.active.background", "#eef0ff"),
    ("list.active.border", "#818cf8"),
    ("table.active.background", "#eef0ff"),
    ("table.active.border", "#818cf8"),
    ("tab.active.foreground", "#18181b"),
    ("base.blue", "#2563eb"),
    ("base.green", "#16a34a"),
    ("base.red", "#dc2626"),
    ("base.yellow", "#d97706"),
];

/// Colors the dark theme changes, as theme-file keys.
const DARK: &[(&str, &str)] = &[
    ("primary.background", "#818cf8"),
    ("primary.hover.background", "#a5b4fc"),
    // Pressed lightens rather than darkens, so the dark label keeps 4.5:1.
    ("primary.active.background", "#c7d2fe"),
    ("primary.foreground", "#1e1b4b"),
    ("progress_bar.background", "#818cf8"),
    ("slider.bar.background", "#818cf8"),
    ("ring", "#818cf8"),
    ("link.foreground", "#a5b4fc"),
    ("link.hover.foreground", "#c7d2fe"),
    ("link.active.foreground", "#c7d2fe"),
    ("group_box.background", "#171717"),
    ("sidebar.accent.background", "#25234a"),
    ("sidebar.accent.foreground", "#e0e7ff"),
    ("sidebar.primary.background", "#818cf8"),
    ("sidebar.primary.foreground", "#1e1b4b"),
    ("list.active.background", "#25234a"),
    ("list.active.border", "#6366f1"),
    ("table.active.background", "#25234a"),
    ("table.active.border", "#6366f1"),
    ("base.blue", "#60a5fa"),
    ("base.green", "#4ade80"),
    ("base.red", "#f87171"),
    ("base.yellow", "#fbbf24"),
];

/// Registers the Threadlane light and dark themes once, before the first
/// appearance change loads one of them.
pub(crate) fn install(cx: &mut App) {
    if !cx.has_global::<Theme>() {
        Theme::change(ThemeMode::Light, None, cx);
    }
    if Theme::global(cx).light_theme.name == LIGHT_NAME {
        return;
    }
    // Without the files the families would not resolve: keep the kit's
    // system fonts rather than ask for a family nobody can draw.
    let fonts = FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect();
    let families = cx
        .text_system()
        .add_fonts(fonts)
        .is_ok()
        .then_some((SANS, MONO));
    let registry = ThemeRegistry::global(cx);
    let light = branded(registry.default_light_theme(), LIGHT_NAME, LIGHT, families);
    let dark = branded(registry.default_dark_theme(), DARK_NAME, DARK, families);
    Theme::update(cx, |theme| {
        if let Some(light) = light {
            theme.light_theme = light;
        }
        if let Some(dark) = dark {
            theme.dark_theme = dark;
        }
    });
}

/// `base` with `overrides` laid over its colors and, when given, the sans and
/// mono families; `None` if the theme file format moved under us, so the kit's
/// own theme stays rather than a broken one.
fn branded(
    base: &ThemeConfig,
    name: &str,
    overrides: &[(&str, &str)],
    families: Option<(&str, &str)>,
) -> Option<Rc<ThemeConfig>> {
    let mut value = serde_json::to_value(base).ok()?;
    let object = value.as_object_mut()?;
    object.insert("name".into(), name.into());
    if let Some((sans, mono)) = families {
        object.insert("font.family".into(), sans.into());
        object.insert("mono_font.family".into(), mono.into());
    }
    let colors = object
        .entry("colors")
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()))
        .as_object_mut()?;
    for (key, color) in overrides {
        colors.insert((*key).into(), (*color).into());
    }
    serde_json::from_value(value).ok().map(Rc::new)
}

#[cfg(test)]
mod tests {
    use super::{DARK, LIGHT, MONO, SANS, branded};
    use gpui_kit::component::{ThemeConfig, ThemeConfigColors};

    #[test]
    fn overrides_land_on_the_theme_colors() {
        let base = ThemeConfig::default();
        let light = branded(&base, "L", LIGHT, Some((SANS, MONO))).expect("light theme");
        let dark = branded(&base, "D", DARK, None).expect("dark theme");
        assert_eq!(light.name.as_ref(), "L");
        let primary = |colors: &ThemeConfigColors| colors.primary.clone();
        assert_eq!(primary(&light.colors).as_deref(), Some("#4338ca"));
        assert_eq!(primary(&dark.colors).as_deref(), Some("#818cf8"));
        let file = serde_json::to_value(&*light).expect("serializes");
        assert_eq!(file["colors"]["base.yellow"], "#d97706");
        assert_eq!(light.font_family.as_deref(), Some(SANS));
        assert_eq!(light.mono_font_family.as_deref(), Some(MONO));
        assert_eq!(dark.font_family, base.font_family);
    }
}
