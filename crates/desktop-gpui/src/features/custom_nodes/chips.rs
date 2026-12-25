//! `status-chips.tsx`: a chip always carries an icon and a text label, so colour is never
//! the only signal.

use gpui_kit::component::Sizable as _;
use gpui_kit::{AnyElement, App, IntoElement as _, SharedString, Styled as _, div, prelude::*, px};
use presentation::ipc::node_dto::{DependencyStateDto, SupportDto};

use super::model::{DASH, GitHealth};
use crate::shared::{
    i18n::{t, tf},
    theme::{PaletteExt as _, RADIUS_FULL},
    ui::{Badge, BadgeVariant, Lucide, TypeRoles as _, spinner, tag_text},
};

pub(super) fn chip(icon: Lucide, variant: BadgeVariant, label: SharedString) -> Badge {
    Badge::new(tag_text(&label))
        .variant(variant)
        .icon(icon)
        .type_tag()
}

/// The outline chip of work in progress; [`Badge`] cannot spin its icon.
pub(super) fn spin_chip(label: SharedString, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_1()
        .rounded(RADIUS_FULL)
        .border_1()
        .border_color(cx.palette().input)
        .px(px(10.))
        .py(px(2.))
        .whitespace_nowrap()
        .type_tag()
        .child(spinner().with_size(px(12.)))
        .child(tag_text(&label))
        .into_any_element()
}

pub(super) fn support_chip(name: SharedString, value: SupportDto, cx: &App) -> Badge {
    let (key, icon, variant) = match value {
        SupportDto::Compatible => (
            "customNodes.support.compatible",
            Lucide::Check,
            BadgeVariant::Default,
        ),
        SupportDto::Incompatible => (
            "customNodes.support.incompatible",
            Lucide::CircleX,
            BadgeVariant::Destructive,
        ),
        SupportDto::Unknown => (
            "common.unknownValue",
            Lucide::CircleHelp,
            BadgeVariant::Muted,
        ),
    };
    let label = tf(
        cx,
        "customNodes.supportLabel",
        &[("name", name.into()), ("support", t(cx, key).into())],
    );
    chip(icon, variant, label)
}

pub(super) fn enabled_chip(enabled: bool, cx: &App) -> Badge {
    if enabled {
        chip(
            Lucide::Check,
            BadgeVariant::Default,
            t(cx, "common.enabled"),
        )
    } else {
        chip(
            Lucide::Square,
            BadgeVariant::Muted,
            t(cx, "common.disabled"),
        )
    }
}

pub(super) fn dependency_chip(state: &DependencyStateDto, cx: &App) -> Badge {
    let (icon, variant, key) = match state {
        DependencyStateDto::Ok => (
            Lucide::ShieldCheck,
            BadgeVariant::Default,
            "customNodes.status.depsOk",
        ),
        DependencyStateDto::Failed => (
            Lucide::TriangleAlert,
            BadgeVariant::Accent,
            "customNodes.status.depsFailed",
        ),
        DependencyStateDto::NotRun => (
            Lucide::Clock,
            BadgeVariant::Muted,
            "customNodes.status.depsNotRun",
        ),
    };
    chip(icon, variant, t(cx, key))
}

pub(super) fn health_chip(health: GitHealth, cx: &App) -> AnyElement {
    let (icon, variant, key) = match health {
        GitHealth::Clean => (
            Lucide::Check,
            BadgeVariant::Default,
            "customNodes.status.clean",
        ),
        GitHealth::Dirty => (
            Lucide::TriangleAlert,
            BadgeVariant::Accent,
            "customNodes.status.localChanges",
        ),
        GitHealth::Unknown => (
            Lucide::CircleHelp,
            BadgeVariant::Muted,
            "customNodes.status.gitUnknown",
        ),
        GitHealth::NotGit => {
            return div()
                .text_xs()
                .text_color(cx.palette().muted_foreground)
                .child(DASH)
                .into_any_element();
        }
    };
    chip(icon, variant, t(cx, key)).into_any_element()
}

pub(super) fn conflict_chip(cx: &App) -> Badge {
    chip(
        Lucide::TriangleAlert,
        BadgeVariant::Accent,
        t(cx, "customNodes.conflict"),
    )
}

pub(super) fn phase_chip(phase: &str, cx: &App) -> AnyElement {
    let (icon, variant, key) = match phase {
        "failed" => (Lucide::CircleX, BadgeVariant::Destructive, "common.failed"),
        "completed" => (Lucide::Check, BadgeVariant::Default, "common.completed"),
        "verified" => (
            Lucide::ShieldCheck,
            BadgeVariant::Default,
            "common.verified",
        ),
        "cleanup_pending" => (
            Lucide::Trash2,
            BadgeVariant::Accent,
            "customNodes.status.cleanupPending",
        ),
        "prepared" => (Lucide::Clock, BadgeVariant::Muted, "common.prepared"),
        _ => {
            let label = match phase {
                "publish_intent" => t(cx, "customNodes.phase.publishIntent"),
                "old_backed_up" => t(cx, "customNodes.phase.oldBackedUp"),
                "published" => t(cx, "customNodes.phase.published"),
                "dependencies_in_progress" => t(cx, "customNodes.phase.dependenciesInProgress"),
                _ => phase.replace('_', " ").into(),
            };
            return spin_chip(label, cx);
        }
    };
    chip(icon, variant, t(cx, key)).into_any_element()
}
