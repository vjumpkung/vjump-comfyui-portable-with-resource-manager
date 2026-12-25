//! The Lucide icons the web UI uses, under their `lucide-react` names.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, IconName, IconNamed, icon_assets};
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{AssetSource, Pixels, Result, SharedString, px};

macro_rules! lucide {
    ($($name:ident => $asset:ident,)*) => {
        /// An icon by the name `lucide-react` gives it.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Lucide {
            $($name,)*
        }

        impl Lucide {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            fn asset(self) -> IconName {
                match self {
                    $(Self::$name => IconName::$asset,)*
                }
            }
        }

        icon_assets!(LucideAssets, [$($asset,)*]);
    };
}

// `Trash2` draws `IconName::Trash`: the kit's catalog keeps the two-bar bin there.
lucide! {
    Archive => Archive,
    ArrowDownToLine => ArrowDownToLine,
    ArrowUpCircle => CircleArrowUp,
    Ban => Ban,
    Box => Box,
    Boxes => Boxes,
    Check => Check,
    ChevronDown => ChevronDown,
    ChevronLeft => ChevronLeft,
    ChevronRight => ChevronRight,
    ChevronUp => ChevronUp,
    CircleCheck => CircleCheck,
    CircleHelp => CircleQuestionMark,
    CircleX => CircleX,
    ClipboardCopy => ClipboardCopy,
    Clock => Clock,
    Copy => Copy,
    Cpu => Cpu,
    Download => Download,
    ExternalLink => ExternalLink,
    File => File,
    FileAudio => FileHeadphone,
    FileDown => FileDown,
    FileQuestion => FileQuestionMark,
    FileUp => FileUp,
    Film => Film,
    Fingerprint => FingerprintPattern,
    Folder => Folder,
    FolderInput => FolderInput,
    FolderOpen => FolderOpen,
    Image => Image,
    ImageOff => ImageOff,
    Images => Images,
    Info => Info,
    KeyRound => KeyRound,
    LayoutDashboard => LayoutDashboard,
    Link2 => Link2,
    LoaderCircle => LoaderCircle,
    Moon => Moon,
    OctagonX => OctagonX,
    Pause => Pause,
    Pencil => Pencil,
    Play => Play,
    Plus => Plus,
    Power => Power,
    PowerOff => PowerOff,
    Puzzle => Puzzle,
    RefreshCw => RefreshCw,
    RotateCw => RotateCw,
    Search => Search,
    Settings => Settings,
    ShieldAlert => ShieldAlert,
    ShieldCheck => ShieldCheck,
    ShieldQuestion => ShieldQuestionMark,
    Square => Square,
    Star => Star,
    Sun => Sun,
    Trash2 => Trash,
    TriangleAlert => TriangleAlert,
    Workflow => Workflow,
    Wrench => Wrench,
    X => X,
}

impl IconNamed for Lucide {
    fn path(self) -> SharedString {
        self.asset().path()
    }
}

/// The icon at the design's 16px; it takes the surrounding text colour.
pub fn icon(name: Lucide) -> Icon {
    sized_icon(name, px(16.))
}

pub fn sized_icon(name: Lucide, size: Pixels) -> Icon {
    Icon::new(name).with_size(size)
}

/// The application's asset source: the icons above and those GPUI Component draws.
#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match LucideAssets.load(path)? {
            Some(data) => Ok(Some(data)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names = Assets.list(path)?;
        names.extend(LucideAssets.list(path)?);
        names.sort();
        names.dedup();
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AssetSource as _, assets::IconNamed as _};

    use super::{AppAssets, Lucide};

    #[test]
    fn every_icon_is_embedded() {
        for icon in Lucide::ALL {
            let path = icon.path();
            let data = AppAssets.load(&path).expect("asset source");
            assert!(data.is_some(), "{icon:?} at {path}");
        }
    }
}
