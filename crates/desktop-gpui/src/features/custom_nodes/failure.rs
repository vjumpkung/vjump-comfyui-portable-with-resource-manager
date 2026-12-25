//! `failure-notice.tsx`: a refusal as the one next step the backend allows; nothing is
//! overridden silently.

use gpui_kit::{AnyElement, Context, FontWeight, div, prelude::*};

use super::actions::{ActionContext, Retry};
use super::model::FailureKind;
use super::{page::CustomNodesPage, update};
use crate::shared::{
    i18n::{t, tf},
    ui::{Alert, Button, Lucide, error_message},
};

impl CustomNodesPage {
    pub(super) fn failure_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let failure = self.actions.failure.clone()?;
        let kind = failure.kind;
        let informational = matches!(
            kind,
            FailureKind::UpToDate | FailureKind::Busy | FailureKind::Cancelled
        );
        let title = if kind == FailureKind::UpToDate {
            t(cx, "customNodes.upToDate")
        } else {
            let context: ActionContext = failure.context.clone();
            tf(
                cx,
                "customNodes.didNotComplete",
                &[("context", context.label(cx).into())],
            )
        };
        let mut body = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(failure.message.get(cx))
            .when_some(kind.guidance(), |body, key| body.child(t(cx, key)));

        if kind == FailureKind::GitRefused && failure.node_id.is_some() {
            body = body.child(match &self.actions.refused_git {
                None => div()
                    .text_xs()
                    .child(t(cx, "customNodes.readingGit"))
                    .into_any_element(),
                Some(Err(error)) => div()
                    .text_xs()
                    .child(tf(
                        cx,
                        "customNodes.gitReadError",
                        &[("error", error_message(cx, error).into())],
                    ))
                    .into_any_element(),
                Some(Ok(status)) => div()
                    .mt_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(cx, "customNodes.gitStatus")),
                    )
                    .child(update::git_status_view("refused-status", status, cx))
                    .into_any_element(),
            });
        }

        let mut buttons = div().mt_3().flex().flex_wrap().items_center().gap_2();
        let can_retry = failure.retry.is_some();
        if kind == FailureKind::ComfyuiRunning && can_retry {
            let stopping = self.actions.stopping;
            buttons = buttons.child(
                Button::new("stop-and-retry")
                    .sm()
                    .label(t(
                        cx,
                        if stopping {
                            "customNodes.stoppingComfy"
                        } else {
                            "customNodes.stopAndRetry"
                        },
                    ))
                    .disabled(stopping)
                    .on_click(cx.listener(|page, _, _, cx| page.stop_and_retry(cx))),
            );
        }
        if matches!(kind, FailureKind::Busy | FailureKind::EnvironmentInUse)
            && let Some(retry) = failure.retry.clone()
        {
            buttons = buttons.child(
                Button::new("failure-retry")
                    .outline()
                    .sm()
                    .label(t(cx, "common.tryAgain"))
                    .on_click(cx.listener(move |page, _, _, cx| {
                        let retry: Retry = retry.clone();
                        page.retry(retry, cx)
                    })),
            );
        }
        if kind == FailureKind::Stale {
            buttons = match failure.prepare.clone() {
                Some(preparation) => {
                    buttons.child(
                        Button::new("prepare-again")
                            .sm()
                            .label(t(cx, "customNodes.prepareAgain"))
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.prepare(preparation.clone(), cx)
                            })),
                    )
                }
                None => buttons.child(div().text_xs().child(t(cx, "customNodes.freshPlanHint"))),
            };
        }
        if matches!(kind, FailureKind::Dependencies | FailureKind::Cancelled) {
            buttons = buttons.child(
                Button::new("go-repair")
                    .outline()
                    .sm()
                    .label(t(cx, "customNodes.goRepair"))
                    .on_click(cx.listener(|page, _, window, cx| page.go_repair(window, cx))),
            );
        }
        if kind == FailureKind::Recovery {
            let disabled = self.actions.rescanning
                || self
                    .nodes
                    .read(cx)
                    .list()
                    .is_some_and(|l| l.refreshing || l.scanning);
            buttons = buttons.child(
                Button::new("failure-rescan")
                    .outline()
                    .sm()
                    .label(t(cx, "customNodes.rescan"))
                    .disabled(disabled)
                    .on_click(cx.listener(|page, _, _, cx| page.rescan(cx))),
            );
        }
        buttons = buttons.child(
            Button::new("failure-dismiss")
                .ghost()
                .sm()
                .label(t(cx, "common.dismiss"))
                .on_click(cx.listener(|page, _, _, cx| {
                    page.actions.failure = None;
                    cx.notify();
                })),
        );

        let alert = if informational {
            Alert::new()
        } else {
            Alert::destructive()
        };
        Some(
            alert
                .icon(Lucide::TriangleAlert)
                .title(title)
                .child(body)
                .child(buttons)
                .into_any_element(),
        )
    }
}
