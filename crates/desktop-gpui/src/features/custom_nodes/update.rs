//! `update-dialog.tsx`: the repository is inspected first, then only what an update still
//! needs is asked for.

use gpui_kit::{
    AnyElement, App, Context, Entity, Role, SharedString, WeakEntity, Window,
    component::dialog::{DialogDescription, DialogFooter},
    div,
    prelude::*,
    px,
};
use presentation::{
    commands::nodes,
    ipc::{error::IpcError, node_dto::*},
};

use super::model::{DASH, FailureKind, git_refusals, needs_reference};
use super::{actions::Preparation, page::CustomNodesPage};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    theme::{MONO_FONT, PaletteExt as _, RADIUS_MD},
    ui::{
        Alert, Button, InputState, ScrollY as _, TextInput, TypeRoles as _, error_message, label,
    },
};

/// The inspected status. It never fetches, updates or runs node code.
pub(super) fn git_status_view(id: &'static str, status: &NodeGitStatusDto, cx: &App) -> AnyElement {
    let p = *cx.palette();
    let mono = || div().font_family(MONO_FONT).text_xs().line_height(px(16.));
    let entry = |key, value: AnyElement| {
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(
                div()
                    .type_label()
                    .text_color(p.muted_foreground)
                    .child(t(cx, key)),
            )
            .child(value)
    };
    let tree: SharedString = if status.status.trim().is_empty() {
        t(cx, "customNodes.update.cleanTree")
    } else {
        status.status.clone().into()
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .min_w_0()
        .child(
            div()
                .grid()
                .grid_cols(4)
                .gap_x_4()
                .gap_y_1()
                .text_sm()
                .child(entry(
                    "customNodes.branch",
                    mono()
                        .child(
                            status
                                .branch
                                .clone()
                                .map(SharedString::from)
                                .unwrap_or_else(|| t(cx, "customNodes.detached")),
                        )
                        .into_any_element(),
                ))
                .child(entry(
                    "customNodes.commit",
                    mono()
                        .child(status.commit.chars().take(12).collect::<String>())
                        .into_any_element(),
                ))
                .child(entry(
                    "customNodes.upstream",
                    div()
                        .child(t(
                            cx,
                            if status.has_upstream {
                                "customNodes.update.selected"
                            } else {
                                "common.none"
                            },
                        ))
                        .into_any_element(),
                ))
                .child(entry(
                    "customNodes.aheadBehind",
                    div()
                        .child(format!(
                            "{} / {}",
                            count(status.ahead),
                            count(status.behind)
                        ))
                        .into_any_element(),
                )),
        )
        .child(
            div()
                .id(id)
                .role(Role::Group)
                .aria_label(t(cx, "customNodes.gitStatus"))
                .max_h(px(160.))
                .overflow_x_scroll()
                .rounded(RADIUS_MD)
                .border_1()
                .border_color(p.border)
                .bg(p.muted)
                .p_2()
                .font_family(MONO_FONT)
                .text_xs()
                .line_height(px(16.))
                .child(tree)
                .scroll_y(),
        )
        .into_any_element()
}

fn count(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.0}")
    } else {
        DASH.into()
    }
}

pub(super) struct UpdateDialog {
    page: WeakEntity<CustomNodesPage>,
    pub node: InstalledNodeDto,
    status: Option<NodeGitStatusDto>,
    error: Option<IpcError>,
    inspecting: bool,
    generation: u64,
    reference: Entity<InputState>,
}

impl UpdateDialog {
    pub fn new(
        page: WeakEntity<CustomNodesPage>,
        node: InstalledNodeDto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let reference = cx.new(|cx| InputState::new(window, cx));
        cx.observe(&reference, |_, _, cx| cx.notify()).detach();
        let mut dialog = Self {
            page,
            node,
            status: None,
            error: None,
            inspecting: false,
            generation: 0,
            reference,
        };
        if dialog.is_git() {
            dialog.inspect(cx);
        }
        dialog
    }

    fn is_git(&self) -> bool {
        matches!(self.node.source, NodeSourceDto::Git { .. })
    }

    fn inspect(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.inspecting = true;
        let generation = self.generation;
        let node_id = self.node.id.clone();
        let task = Backend::call(cx, move |s| async move {
            nodes::node_git_status(&s, NodeIdInput { node_id }).await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |dialog, cx| {
                if dialog.generation != generation {
                    return;
                }
                dialog.inspecting = false;
                match result {
                    Ok(status) => {
                        dialog.status = Some(status);
                        dialog.error = None;
                    }
                    Err(error) => dialog.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn inspect_button(&self, id: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new(id)
            .outline()
            .sm()
            .label(t(cx, "customNodes.inspectAgain"))
            .on_click(cx.listener(|dialog, _, _, cx| dialog.inspect(cx)))
    }
}

impl Render for UpdateDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let git = self.is_git();
        let target = self.reference.read(cx).value().trim().to_string();
        let refusals = self.status.as_ref().map(git_refusals).unwrap_or_default();
        let needs = self.status.as_ref().is_some_and(needs_reference);
        let blocked =
            git && (self.status.is_none() || !refusals.is_empty() || (needs && target.is_empty()));

        let mut body = div()
            .flex()
            .flex_col()
            .gap_6()
            .text_sm()
            .line_height(px(20.))
            .child(DialogDescription::new().child(t(
                cx,
                if git {
                    "customNodes.update.gitHint"
                } else {
                    "customNodes.update.registryHint"
                },
            )));
        if git && self.status.is_none() && self.error.is_none() {
            body = body.child(
                div()
                    .text_color(cx.palette().muted_foreground)
                    .child(t(cx, "customNodes.inspecting")),
            );
        }
        if let Some(error) = &self.error {
            let mut message = error_message(cx, error).to_string();
            if FailureKind::of(&error.code) == FailureKind::GitUnavailable {
                message.push(' ');
                message.push_str(&t(cx, "customNodes.guidance.gitUnavailable"));
            }
            let button = self.inspect_button("inspect-after-error", cx);
            body = body.child(
                Alert::destructive()
                    .title(t(cx, "customNodes.inspectionError"))
                    .description(message)
                    .child(div().mt_3().flex().child(button)),
            );
        }
        if let Some(status) = &self.status {
            body = body.child(git_status_view("update-status", status, cx));
        }
        if !refusals.is_empty() {
            let button = self.inspect_button("inspect-after-refusal", cx);
            body = body.child(
                Alert::destructive()
                    .title(t(cx, "customNodes.refusedTitle"))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .mb_2()
                            .children(refusals.iter().map(|key| t(cx, key))),
                    )
                    .child(t(cx, "customNodes.resolveHint"))
                    .child(div().mt_3().flex().child(button)),
            );
        }
        if needs && refusals.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(label(t(cx, "customNodes.targetRequired")))
                    .child(
                        TextInput::new(&self.reference)
                            .accessibility_label(t(cx, "customNodes.targetRequired"))
                            .font_family(MONO_FONT),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.palette().muted_foreground)
                            .child(t(cx, "customNodes.targetHint")),
                    ),
            );
        }
        let node_id = self.node.id.clone();
        body.child(
            DialogFooter::new()
                .child(
                    Button::new("update-cancel")
                        .outline()
                        .label(t(cx, "common.cancel"))
                        .on_click(cx.listener(|dialog, _, _, cx| {
                            let _ = dialog.page.update(cx, |page, cx| {
                                page.update_dialog = None;
                                cx.notify();
                            });
                        })),
                )
                .child(
                    Button::new("update-prepare")
                        .label(t(cx, "customNodes.prepareUpdate"))
                        .disabled(blocked)
                        .on_click(cx.listener(move |dialog, _, _, cx| {
                            let preparation = Preparation::Update {
                                node_id: node_id.clone(),
                                reference: (!target.is_empty()).then(|| target.clone()),
                            };
                            let _ = dialog.page.update(cx, |page, cx| {
                                page.update_dialog = None;
                                page.prepare(preparation, cx);
                                cx.notify();
                            });
                        })),
                ),
        )
    }
}

/// The dialog's title.
pub(super) fn title(node: &InstalledNodeDto, cx: &App) -> SharedString {
    tf(
        cx,
        "customNodes.updateName",
        &[("name", (&node.name).into())],
    )
}
