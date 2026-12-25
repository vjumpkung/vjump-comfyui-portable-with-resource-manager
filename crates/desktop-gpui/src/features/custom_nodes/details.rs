//! `node-details.tsx`: the actions of the active node, kept beside the table.

use gpui_kit::{AnyElement, App, Context, FontWeight, Role, SharedString, div, prelude::*, px};
use presentation::ipc::node_dto::*;

use super::model::{
    git_health, repository_of, retry_unavailable, source_label, update_unavailable,
};
use super::{actions::Change, actions::Preparation, chips, page::CustomNodesPage};
use crate::shared::{
    i18n::{t, tf},
    theme::{MONO_FONT, PaletteExt as _, RADIUS_XL},
    ui::{Button, Lucide},
};

fn reason_line(key: &'static str, reason: &'static str, cx: &App) -> SharedString {
    tf(cx, key, &[("reason", t(cx, reason).into())])
}

impl CustomNodesPage {
    pub(super) fn node_details(
        &self,
        node: &InstalledNodeDto,
        paused: bool,
        repair: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *cx.palette();
        let update_reason = update_unavailable(node, repair);
        let retry_reason = retry_unavailable(node);
        let source = source_label(&node.source, &t(cx, "customNodes.manualSource"));

        let mut actions = div().flex().flex_wrap().gap_2().child(
            Button::new("node-update")
                .outline()
                .icon(Lucide::ArrowUpCircle)
                .label(t(cx, "common.update"))
                .disabled(paused || update_reason.is_some())
                .on_click({
                    let node = node.clone();
                    cx.listener(move |page, _, window, cx| {
                        page.open_update(node.clone(), window, cx)
                    })
                }),
        );
        actions = actions.child(
            Button::new("node-retry")
                .outline()
                .icon(Lucide::RotateCw)
                .label(t(cx, "customNodes.retryDependencies"))
                .disabled(paused || retry_reason.is_some())
                .on_click({
                    let node_id = node.id.clone();
                    cx.listener(move |page, _, _, cx| {
                        page.prepare(
                            Preparation::Retry {
                                node_id: node_id.clone(),
                            },
                            cx,
                        )
                    })
                }),
        );
        let (toggle, icon, label) = if node.enabled {
            (Change::Disable, Lucide::PowerOff, "common.disable")
        } else {
            (Change::Enable, Lucide::Power, "common.enable")
        };
        for (id, change, icon, label) in [
            ("node-toggle", toggle, icon, label),
            (
                "node-uninstall",
                Change::Uninstall,
                Lucide::Trash2,
                "common.uninstall",
            ),
        ] {
            let node = node.clone();
            let button = Button::new(id)
                .icon(icon)
                .label(t(cx, label))
                .disabled(paused)
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.confirm = Some((change, node.clone()));
                    cx.notify();
                }));
            actions = actions.child(if change == Change::Uninstall {
                button.destructive()
            } else {
                button.outline()
            });
        }
        actions = actions.child(
            Button::new("node-reveal")
                .outline()
                .icon(Lucide::FolderOpen)
                .label(t(cx, "common.showInExplorer"))
                .on_click({
                    let id = node.id.clone();
                    cx.listener(move |page, _, window, cx| {
                        page.reveal(Some(id.clone()), window, cx)
                    })
                }),
        );
        if let Some(repository) = repository_of(node) {
            let repository = repository.to_string();
            actions = actions.child(
                Button::new("node-repository")
                    .ghost()
                    .label(t(cx, "customNodes.openRepository"))
                    .icon_end(Lucide::ExternalLink)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.open_repository(repository.clone(), window, cx)
                    })),
            );
        }

        let mut reasons = Vec::new();
        if let Some(reason) = update_reason {
            reasons.push(reason_line("customNodes.updateUnavailable", reason, cx));
        }
        // Installed dependencies need no explanation.
        if let Some(reason) = retry_reason
            && node.dependencies != DependencyStateDto::Ok
        {
            reasons.push(reason_line("customNodes.retryUnavailable", reason, cx));
        }

        div()
            .id("node-details")
            .role(Role::Region)
            .aria_label(tf(
                cx,
                "customNodes.actionsFor",
                &[("name", (&node.name).into())],
            ))
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .rounded(RADIUS_XL)
            .border_1()
            .border_color(p.border)
            .bg(p.card)
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_xl()
                            .line_height(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .child(node.name.clone()),
                    )
                    .child(
                        div()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .line_height(px(16.))
                            .text_color(p.muted_foreground)
                            .child(source),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(chips::enabled_chip(node.enabled, cx))
                    .child(chips::dependency_chip(&node.dependencies, cx))
                    .child(chips::health_chip(git_health(node), cx))
                    .when(node.conflict, |row| row.child(chips::conflict_chip(cx))),
            )
            .child(actions)
            .when(!reasons.is_empty(), |section| {
                section.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .text_xs()
                        .line_height(px(16.))
                        .text_color(p.muted_foreground)
                        .children(reasons),
                )
            })
            .into_any_element()
    }
}
