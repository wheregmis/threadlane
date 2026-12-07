//! Threadlane's own look on top of the kit's default theme: an indigo accent
//! for the one primary action on a screen, a warm rail, and status hues that
//! read the same in light and dark.

use std::rc::Rc;

use gpui_kit::App;
use gpui_kit::component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};

const LIGHT_NAME: &str = "Threadlane Light";
const DARK_NAME: &str = "Threadlane Dark";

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
    let registry = ThemeRegistry::global(cx);
    let light = branded(registry.default_light_theme(), LIGHT_NAME, LIGHT);
    let dark = branded(registry.default_dark_theme(), DARK_NAME, DARK);
    Theme::update(cx, |theme| {
        if let Some(light) = light {
            theme.light_theme = light;
        }
        if let Some(dark) = dark {
            theme.dark_theme = dark;
        }
    });
}

/// `base` with `overrides` laid over its colors; `None` if the theme file
/// format moved under us, so the kit's own theme stays rather than a broken one.
fn branded(base: &ThemeConfig, name: &str, overrides: &[(&str, &str)]) -> Option<Rc<ThemeConfig>> {
    let mut value = serde_json::to_value(base).ok()?;
    let object = value.as_object_mut()?;
    object.insert("name".into(), name.into());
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
    use super::{DARK, LIGHT, branded};
    use gpui_kit::component::{ThemeConfig, ThemeConfigColors};

    #[test]
    fn overrides_land_on_the_theme_colors() {
        let base = ThemeConfig::default();
        let light = branded(&base, "L", LIGHT).expect("light theme");
        let dark = branded(&base, "D", DARK).expect("dark theme");
        assert_eq!(light.name.as_ref(), "L");
        let primary = |colors: &ThemeConfigColors| colors.primary.clone();
        assert_eq!(primary(&light.colors).as_deref(), Some("#4338ca"));
        assert_eq!(primary(&dark.colors).as_deref(), Some("#818cf8"));
        let file = serde_json::to_value(&*light).expect("serializes");
        assert_eq!(file["colors"]["base.yellow"], "#d97706");
    }
}
