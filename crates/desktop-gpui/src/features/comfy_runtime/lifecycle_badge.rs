//! `lifecycle-badge.tsx`.

use gpui_kit::{App, SharedString};
use presentation::ipc::comfy_dto::LifecycleDto;

use crate::shared::{
    i18n::t,
    ui::{Badge, BadgeVariant, Lucide, TypeRoles as _, tag_text},
};

/// The word for a lifecycle; `None` while the first status is on its way.
pub fn lifecycle_label(cx: &App, lifecycle: Option<LifecycleDto>) -> SharedString {
    t(
        cx,
        match lifecycle {
            Some(LifecycleDto::Stopped) => "runtime.lifecycle.stopped",
            Some(LifecycleDto::Starting) => "runtime.lifecycle.starting",
            Some(LifecycleDto::Running) => "runtime.lifecycle.running",
            Some(LifecycleDto::Stopping) => "runtime.lifecycle.stopping",
            Some(LifecycleDto::Crashed) => "runtime.lifecycle.crashed",
            None => "runtime.lifecycle.connecting",
        },
    )
}

/// The status chip: the word, with an icon so that colour is not the only cue.
pub fn lifecycle_badge(cx: &App, lifecycle: Option<LifecycleDto>) -> Badge {
    let (variant, icon) = match lifecycle {
        Some(LifecycleDto::Running) => (BadgeVariant::Default, Lucide::Check),
        Some(LifecycleDto::Crashed) => (BadgeVariant::Destructive, Lucide::CircleX),
        Some(LifecycleDto::Starting | LifecycleDto::Stopping) | None => {
            (BadgeVariant::Secondary, Lucide::LoaderCircle)
        }
        Some(LifecycleDto::Stopped) => (BadgeVariant::Muted, Lucide::Square),
    };
    Badge::new(tag_text(&lifecycle_label(cx, lifecycle)))
        .variant(variant)
        .icon(icon)
        .type_tag()
}
