//! `status-chip.tsx`: a state as an icon and an uppercase tag.

use gpui_kit::App;
use presentation::ipc::download_dto::DownloadStateDto;

use crate::shared::{
    i18n::t,
    ui::{Badge, BadgeVariant, Lucide, TypeRoles as _, tag_text},
};

pub(super) fn status_chip(cx: &App, state: DownloadStateDto) -> Badge {
    use BadgeVariant as V;
    use DownloadStateDto::*;
    let (key, variant, icon) = match state {
        Queued => ("downloads.status.queued", V::Muted, Lucide::Clock),
        Resolving => (
            "downloads.status.resolving",
            V::Outline,
            Lucide::LoaderCircle,
        ),
        Downloading => (
            "downloads.status.downloading",
            V::Secondary,
            Lucide::ArrowDownToLine,
        ),
        Verifying => (
            "downloads.status.verifying",
            V::Outline,
            Lucide::LoaderCircle,
        ),
        Paused => ("downloads.status.paused", V::Accent, Lucide::Pause),
        Completed => ("common.completed", V::Default, Lucide::Check),
        Failed => ("common.failed", V::Destructive, Lucide::CircleX),
        Cancelled => ("common.cancelled", V::Muted, Lucide::Ban),
    };
    Badge::new(tag_text(&t(cx, key)))
        .variant(variant)
        .icon(icon)
        .type_tag()
}

/// A completed file: verified against a published checksum, or only locally hashed.
pub(super) fn integrity_chip(cx: &App, verified: bool) -> Badge {
    let (key, variant, icon) = if verified {
        (
            "common.verified",
            BadgeVariant::Default,
            Lucide::ShieldCheck,
        )
    } else {
        (
            "downloads.unverified",
            BadgeVariant::Outline,
            Lucide::ShieldQuestion,
        )
    };
    Badge::new(tag_text(&t(cx, key)))
        .variant(variant)
        .icon(icon)
        .type_tag()
}
