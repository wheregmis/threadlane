//! Icons used by the desktop and the kit source registered to load them.

use std::borrow::Cow;

use gpui_kit::assets::{AllAssets, IconName, IconNamed};
use gpui_kit::{AssetSource, Result, SharedString};
use threadlane_core::model::BackendKind;

/// The kit's icons plus the providers' marks, which the kit does not carry.
pub(super) struct DesktopAssets;

const PROVIDER_ICONS: [(&str, &[u8]); 4] = [
    (
        "providers/claude.svg",
        include_bytes!("../resources/providers/claude.svg"),
    ),
    (
        "providers/codex.svg",
        include_bytes!("../resources/providers/codex.svg"),
    ),
    (
        "providers/antigravity.svg",
        include_bytes!("../resources/providers/antigravity.svg"),
    ),
    (
        "providers/opencode.svg",
        include_bytes!("../resources/providers/opencode.svg"),
    ),
];

impl AssetSource for DesktopAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match PROVIDER_ICONS.iter().find(|(known, _)| *known == path) {
            Some((_, svg)) => Ok(Some(Cow::Borrowed(svg))),
            None => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        AllAssets.list(path)
    }
}

/// A provider's mark, drawn in the current text colour.
#[derive(Clone, Copy, Debug)]
pub(super) struct ProviderIcon(pub BackendKind);

impl IconNamed for ProviderIcon {
    fn path(self) -> SharedString {
        format!("providers/{}.svg", self.0.as_str()).into()
    }
}

macro_rules! desktop_icons {
    ($($name:ident),+ $(,)?) => {
        /// Desktop icons selected from the kit's full catalog.
        #[derive(Clone, Copy, Debug)]
        pub(super) enum AppIcon {
            $($name),+
        }

        impl IconNamed for AppIcon {
            fn path(self) -> SharedString {
                match self {
                    $(Self::$name => IconName::$name.path()),+
                }
            }
        }

        #[cfg(test)]
        const USED_ICONS: &[AppIcon] = &[$(AppIcon::$name),+];
    };
}

desktop_icons!(
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    BookOpen,
    Bot,
    CalendarClock,
    CalendarPlus,
    ChartColumn,
    Check,
    ChevronDown,
    ChevronRight,
    CircleAlert,
    CircleCheck,
    CircleDashed,
    Clock,
    Columns3,
    Copy,
    CornerUpLeft,
    ExternalLink,
    FileText,
    Folder,
    FolderOpen,
    FolderPlus,
    GitBranch,
    GitFork,
    House,
    Inbox,
    Info,
    KeyRound,
    ListPlus,
    MessagesSquare,
    Minus,
    Monitor,
    PanelLeft,
    PanelLeftClose,
    PanelLeftOpen,
    PanelRightClose,
    PanelRightOpen,
    Pause,
    Pencil,
    Play,
    Plus,
    RotateCcw,
    Save,
    Search,
    Send,
    Settings,
    ShieldOff,
    SlidersHorizontal,
    Square,
    Trash,
    Unlink,
    UserPlus,
    X,
);

#[cfg(test)]
mod tests {
    use gpui_kit::AssetSource as _;

    use threadlane_core::model::BackendKind;

    use super::{DesktopAssets, IconNamed as _, ProviderIcon, USED_ICONS};

    #[test]
    fn every_desktop_icon_loads_from_the_registered_assets() {
        for icon in USED_ICONS {
            let path = icon.path();
            let bytes = DesktopAssets.load(&path);
            assert!(
                matches!(bytes, Ok(Some(ref svg)) if !svg.is_empty()),
                "{icon:?} must load SVG bytes from {path}: {bytes:?}"
            );
        }
        for kind in BackendKind::ALL {
            let path = ProviderIcon(*kind).path();
            assert!(
                matches!(DesktopAssets.load(&path), Ok(Some(svg)) if !svg.is_empty()),
                "{kind} must have a mark at {path}"
            );
        }
    }
}
