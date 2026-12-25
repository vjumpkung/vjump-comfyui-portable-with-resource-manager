//! The pages of the shell.

use crate::shared::ui::Lucide;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavId {
    #[default]
    Overview,
    Comfyui,
    Downloads,
    Models,
    CustomNodes,
    Gallery,
    Environment,
    Settings,
}

/// In sidebar order.
pub const NAV: [NavId; 8] = [
    NavId::Overview,
    NavId::Comfyui,
    NavId::Downloads,
    NavId::Models,
    NavId::CustomNodes,
    NavId::Gallery,
    NavId::Environment,
    NavId::Settings,
];

impl NavId {
    pub fn id(self) -> &'static str {
        match self {
            Self::Overview => "nav-overview",
            Self::Comfyui => "nav-comfyui",
            Self::Downloads => "nav-downloads",
            Self::Models => "nav-models",
            Self::CustomNodes => "nav-custom-nodes",
            Self::Gallery => "nav-gallery",
            Self::Environment => "nav-environment",
            Self::Settings => "nav-settings",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Overview => "nav.overview",
            Self::Comfyui => "nav.comfyui",
            Self::Downloads => "nav.downloads",
            Self::Models => "nav.models",
            Self::CustomNodes => "nav.customNodes",
            Self::Gallery => "nav.gallery",
            Self::Environment => "nav.environment",
            Self::Settings => "nav.settings",
        }
    }

    pub fn icon(self) -> Lucide {
        match self {
            Self::Overview => Lucide::LayoutDashboard,
            Self::Comfyui => Lucide::Workflow,
            Self::Downloads => Lucide::Download,
            Self::Models => Lucide::Boxes,
            Self::CustomNodes => Lucide::Puzzle,
            Self::Gallery => Lucide::Images,
            Self::Environment => Lucide::Cpu,
            Self::Settings => Lucide::Settings,
        }
    }
}
