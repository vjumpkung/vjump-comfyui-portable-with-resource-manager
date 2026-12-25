//! `status-badge.tsx`: a backend status as an icon and an uppercase tag.

use gpui_kit::prelude::*;
use gpui_kit::{App, SharedString, Window};

use super::{Badge, BadgeVariant, Lucide, TypeRoles as _, tag_text};
use crate::shared::i18n::t;

/// The translation key of a known status.
fn label_key(status: &str) -> Option<&'static str> {
    Some(match status {
        "verified" => "status.verified",
        "succeeded" => "status.succeeded",
        "ready" => "status.ready",
        "running" => "status.running",
        "registered" => "status.registered",
        "provisioning" => "status.provisioning",
        "failed" => "status.failed",
        "error" => "status.error",
        "repair_required" => "status.repairRequired",
        "warning" => "status.warning",
        "interrupted" => "status.interrupted",
        "pending" => "status.pending",
        "skipped" => "status.skipped",
        "cancelled" => "status.cancelled",
        "prepared" => "status.prepared",
        "installed" => "status.installed",
        "queued" => "status.queued",
        "paused" => "status.paused",
        "completed" => "status.completed",
        "starting" => "status.starting",
        "stopping" => "status.stopping",
        "stopped" => "status.stopped",
        "unverified" => "status.unverified",
        "downloading" => "status.downloading",
        _ => return None,
    })
}

fn appearance(status: &str) -> (Lucide, BadgeVariant) {
    match status {
        "verified" | "succeeded" | "ready" => (Lucide::Check, BadgeVariant::Default),
        "running" | "registered" | "provisioning" => {
            (Lucide::LoaderCircle, BadgeVariant::Secondary)
        }
        "failed" | "error" => (Lucide::CircleX, BadgeVariant::Destructive),
        "repair_required" | "warning" | "interrupted" => (Lucide::Wrench, BadgeVariant::Accent),
        _ => (Lucide::Clock, BadgeVariant::Muted),
    }
}

/// ```ignore
/// StatusBadge::new("repair_required")
/// ```
#[derive(IntoElement)]
pub struct StatusBadge {
    status: SharedString,
}

impl StatusBadge {
    pub fn new(status: impl Into<SharedString>) -> Self {
        Self {
            status: status.into(),
        }
    }
}

impl RenderOnce for StatusBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (icon, variant) = appearance(&self.status);
        let text = match label_key(&self.status) {
            Some(key) => t(cx, key),
            None => self.status.replace('_', " ").into(),
        };
        Badge::new(tag_text(&text))
            .variant(variant)
            .icon(icon)
            .type_tag()
    }
}

#[cfg(test)]
mod tests {
    use super::{BadgeVariant, Lucide, appearance, label_key};

    #[test]
    fn groups_statuses_as_the_web_badge_does() {
        assert_eq!(appearance("ready"), (Lucide::Check, BadgeVariant::Default));
        assert_eq!(
            appearance("provisioning"),
            (Lucide::LoaderCircle, BadgeVariant::Secondary)
        );
        assert_eq!(
            appearance("error"),
            (Lucide::CircleX, BadgeVariant::Destructive)
        );
        assert_eq!(
            appearance("repair_required"),
            (Lucide::Wrench, BadgeVariant::Accent)
        );
        assert_eq!(appearance("queued"), (Lucide::Clock, BadgeVariant::Muted));
        assert_eq!(label_key("repair_required"), Some("status.repairRequired"));
        assert_eq!(label_key("mystery_state"), None);
    }
}
