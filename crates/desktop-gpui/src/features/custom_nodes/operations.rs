//! `operations-panel.tsx`: unfinished and recent operations, and one operation's log.

use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, Role, SharedString, Window, div, prelude::*, px,
};
use presentation::ipc::node_dto::*;

use super::{chips, page::CustomNodesPage};
use crate::shared::{
    i18n::{t, tf},
    stores::NodeOperationWatch,
    theme::{PaletteExt as _, RADIUS_LG},
    ui::{Alert, BadgeVariant, Button, LogView, Lucide, error_message},
};

/// `KIND_LABEL`.
pub(super) fn kind_key(kind: &OperationKindDto) -> &'static str {
    match kind {
        OperationKindDto::Install => "common.install",
        OperationKindDto::Update => "common.update",
        OperationKindDto::RetryDependencies => "customNodes.retryDependencies",
        OperationKindDto::Enable => "common.enable",
        OperationKindDto::Disable => "common.disable",
        OperationKindDto::Uninstall => "common.uninstall",
    }
}

/// `customNodes.recycleBin` on Windows, `customNodes.trash` elsewhere.
pub(super) fn trash_name(cx: &App) -> SharedString {
    t(
        cx,
        if cfg!(windows) {
            "customNodes.recycleBin"
        } else {
            "customNodes.trash"
        },
    )
}

/// The operation shown in the detail dialog.
pub(super) struct Detail {
    pub id: String,
    watch: Entity<NodeOperationWatch>,
    log: Entity<LogView>,
}

impl CustomNodesPage {
    pub(super) fn open_detail(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let watch = cx.new(|cx| NodeOperationWatch::new(id.clone(), cx));
        cx.observe(&watch, |_, _, cx| cx.notify()).detach();
        let log = cx.new(|cx| LogView::lines(window, cx));
        self.detail = Some(Detail { id, watch, log });
        cx.notify();
    }

    /// An authoritative `log_tail` replaces the live buffer: the two overlap and are never
    /// merged.
    fn detail_lines(&self, detail: &Detail, cx: &App) -> Vec<String> {
        match detail.watch.read(cx).data() {
            Some(status) => status.log_tail.clone(),
            None => self
                .nodes
                .read(cx)
                .logs()
                .iter()
                .filter(|entry| entry.operation_id == detail.id)
                .map(|entry| entry.line.clone())
                .collect(),
        }
    }

    /// Keeps the log view up to date; runs when the page changes, never while rendering.
    pub(super) fn sync_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else {
            return;
        };
        let lines = self.detail_lines(detail, cx);
        detail
            .log
            .update(cx, |log, cx| log.set_lines(&lines, None, window, cx));
    }

    pub(super) fn detail_content(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = *cx.palette();
        let mut body = div().flex().flex_col().gap_4().min_w_0().text_sm();
        let Some(detail) = &self.detail else {
            return body.into_any_element();
        };
        let watch = detail.watch.read(cx);
        if watch.is_pending() {
            body = body.child(
                div()
                    .text_color(p.muted_foreground)
                    .child(t(cx, "customNodes.operation.loading")),
            );
        }
        if let Some(error) = watch.error() {
            body = body.child(
                div()
                    .text_color(p.destructive_ink)
                    .child(error_message(cx, error)),
            );
        }
        if let Some(operation) = watch.data() {
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(operation.node_name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.muted_foreground)
                            .child(t(cx, kind_key(&operation.kind))),
                    )
                    .child(chips::phase_chip(&operation.phase, cx)),
            );
            if let Some(failure) = &operation.failure {
                body = body.child(div().text_color(p.destructive_ink).child(failure.clone()));
            }
        }
        if !self.detail_lines(detail, cx).is_empty() {
            body = body.child(detail.log.clone());
        } else if watch.data().is_some() {
            body = body.child(
                div()
                    .text_color(p.muted_foreground)
                    .child(t(cx, "customNodes.operation.noLogs")),
            );
        }
        body.into_any_element()
    }

    fn operation_row(
        &self,
        group: &'static str,
        operation: &OperationDto,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *cx.palette();
        let id = |part: &str| SharedString::from(format!("{group}-{part}-{}", operation.id));
        let kind = t(cx, kind_key(&operation.kind));
        let mut line = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(operation.node_name.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(p.muted_foreground)
                    .child(kind.clone()),
            )
            .child(chips::phase_chip(&operation.phase, cx));
        if operation.blocks_start {
            line = line.child(chips::chip(
                Lucide::TriangleAlert,
                BadgeVariant::Accent,
                t(cx, "customNodes.operation.blocksStart"),
            ));
            let disabled = self.actions.resolving || self.actions.rescanning;
            line = line.child(
                Button::new(id("keep"))
                    .outline()
                    .sm()
                    .label(t(cx, "customNodes.operation.keepFiles"))
                    .accessibility_label(tf(
                        cx,
                        "customNodes.operation.keepFilesOf",
                        &[("name", (&operation.node_name).into())],
                    ))
                    .disabled(disabled)
                    .on_click({
                        let operation = operation.clone();
                        cx.listener(move |page, _, _, cx| {
                            page.keep_files = Some(operation.clone());
                            cx.notify();
                        })
                    }),
            );
        }
        line = line.child(
            div().ml_auto().child(
                Button::new(id("details"))
                    .ghost()
                    .sm()
                    .label(t(cx, "customNodes.operation.details"))
                    .accessibility_label(tf(
                        cx,
                        "customNodes.operation.showDetailsOf",
                        &[
                            ("action", kind.to_lowercase().into()),
                            ("name", (&operation.node_name).into()),
                        ],
                    ))
                    .on_click({
                        let operation = operation.id.clone();
                        cx.listener(move |page, _, window, cx| {
                            page.open_detail(operation.clone(), window, cx)
                        })
                    }),
            ),
        );
        let note: Option<SharedString> = match operation.phase.as_str() {
            "cleanup_pending" => Some(tf(
                cx,
                "customNodes.operation.cleanupHint",
                &[("trash", trash_name(cx).into())],
            )),
            "verified" => Some(t(cx, "customNodes.operation.verifiedCleanup")),
            _ => None,
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(p.border)
            .p_3()
            .child(line)
            .when_some(operation.failure.clone(), |row, failure| {
                row.child(div().text_sm().text_color(p.destructive_ink).child(failure))
            })
            .when_some(note, |row, note| {
                row.child(div().text_xs().text_color(p.muted_foreground).child(note))
            })
            .into_any_element()
    }

    pub(super) fn operations_panel(
        &self,
        unresolved: &[OperationDto],
        recent: &[OperationDto],
        scanning: bool,
        refreshing: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *cx.palette();
        let rescanning = self.actions.rescanning || scanning;
        let title = t(cx, "customNodes.operation.title");
        let mut section = div()
            .id("node-operations")
            .role(Role::Region)
            .aria_label(title.clone())
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .text_xl()
                            .line_height(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(
                        Button::new("operations-rescan")
                            .outline()
                            .icon(Lucide::RefreshCw)
                            .loading(rescanning || refreshing)
                            .label(t(cx, "customNodes.operation.rescanRecovery"))
                            .disabled(rescanning || refreshing || self.actions.resolving)
                            .on_click(cx.listener(|page, _, _, cx| page.rescan(cx))),
                    ),
            );

        let blocking: Vec<_> = unresolved
            .iter()
            .filter(|o| o.blocks_start)
            .map(|o| o.node_name.clone())
            .collect();
        if !blocking.is_empty() {
            section = section.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(t(cx, "customNodes.operation.blockedTitle"))
                    .description(tf(
                        cx,
                        "customNodes.operation.recoveryHint",
                        &[("names", blocking.join(", ").into())],
                    )),
            );
        }
        for (error, key) in [
            (
                &self.actions.rescan_error,
                "customNodes.operation.rescanFailed",
            ),
            (&self.actions.resolve_error, "customNodes.resolve.failed"),
        ] {
            if let Some(error) = error {
                section = section.child(
                    Alert::destructive()
                        .icon(Lucide::TriangleAlert)
                        .title(t(cx, key))
                        .description(error_message(cx, error)),
                );
            }
        }
        for (group, key, operations) in [
            ("unfinished", "customNodes.operation.unfinished", unresolved),
            ("recent", "customNodes.operation.recent", recent),
        ] {
            if operations.is_empty() {
                continue;
            }
            let rows: Vec<_> = operations
                .iter()
                .map(|operation| self.operation_row(group, operation, cx))
                .collect();
            section = section.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(cx, key)),
                    )
                    .children(rows),
            );
        }
        if recent.is_empty() && unresolved.is_empty() {
            section = section.child(
                div()
                    .text_sm()
                    .text_color(p.muted_foreground)
                    .child(t(cx, "customNodes.operation.empty")),
            );
        }
        section.into_any_element()
    }
}
