//! `versions-panel.tsx`: the installed revision, updates and release tags.
use super::*;
use UpdateTargetDto::*;
pub(super) fn revision(r: &RevisionDto) -> String {
    let short = r.commit.chars().take(8).collect::<String>();
    match r.tag.as_ref().or(r.branch.as_ref()) {
        Some(name) => format!("{name} ({short})"),
        None => short,
    }
}
fn target(input: &UpdateInput, cx: &App) -> SharedString {
    let stop = input.stop_running;
    match &input.target {
        LatestRelease => t(
            cx,
            if stop {
                "runtime.versions.confirm.latestReleaseStop"
            } else {
                "runtime.versions.confirm.latestRelease"
            },
        ),
        LatestCommit => t(
            cx,
            if stop {
                "runtime.versions.confirm.latestCommitStop"
            } else {
                "runtime.versions.confirm.latestCommit"
            },
        ),
        BranchFfOnly => t(
            cx,
            if stop {
                "runtime.versions.confirm.upstreamStop"
            } else {
                "runtime.versions.confirm.upstream"
            },
        ),
        Tag { name } => tf(
            cx,
            if stop {
                "runtime.versions.confirm.tagStop"
            } else {
                "runtime.versions.confirm.tag"
            },
            &[("name", name.into())],
        ),
    }
}
impl ComfyPage {
    pub(super) fn load_versions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let task = Backend::call(cx, |s| async move { comfy_list_versions(&s).await });
        Self::finish(task, w, cx, |this, r, _, _| {
            if let Ok(v) = &r
                && !v.tags.contains(&this.tag)
            {
                this.tag = v.tags.first().cloned().unwrap_or_default()
            }
            this.versions = Some(r)
        });
    }
    /// ComfyUI is up, so an update has to stop it first.
    fn running(&self, cx: &App) -> bool {
        matches!(
            self.runtime.read(cx).status().map(|s| s.lifecycle),
            Some(LifecycleDto::Running | LifecycleDto::Starting)
        )
    }
    fn ask(&mut self, target: UpdateTargetDto, w: &mut Window, cx: &mut Context<Self>) {
        self.refused = None;
        self.request = Some(UpdateInput {
            target,
            stop_running: false,
            retry: None,
        });
        cx.notify();
        self.open_version_dialog(w, cx);
    }
    fn open_version_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        self.version_dialog = Some(dialogs::open(w, cx, move |d, _, cx| {
            let Some(page) = weak.upgrade() else { return d };
            let this = page.read(cx);
            let pending = this.updating;
            let running = this.running(cx);
            let Some(request) = this.request.clone() else {
                return d;
            };
            let body = target(
                &UpdateInput {
                    stop_running: request.stop_running || running,
                    ..request
                },
                cx,
            );
            d.title(t(cx, "runtime.versions.update"))
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, _| !pending)
                .close_button(!pending)
                .child(
                    div()
                        .line_height(px(20.))
                        .text_color(cx.palette().muted_foreground)
                        .child(body),
                )
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel")
                                .outline()
                                .label(t(cx, "common.cancel"))
                                .disabled(pending)
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            Button::new("confirm-update")
                                .label(t(
                                    cx,
                                    if pending {
                                        "runtime.versions.updating"
                                    } else if running {
                                        "runtime.versions.stopUpdate"
                                    } else {
                                        "common.update"
                                    },
                                ))
                                .disabled(pending)
                                .on_click(move |_, w, cx| {
                                    page.update(cx, |this, cx| {
                                        let running = this.running(cx);
                                        let Some(mut input) = this.request.clone() else {
                                            return;
                                        };
                                        input.stop_running |= running;
                                        this.update_version(input, true, w, cx)
                                    })
                                }),
                        ),
                )
        }));
    }
    /// `from_dialog`: the confirmation is open and stays open until the answer.
    fn update_version(
        &mut self,
        mut input: UpdateInput,
        from_dialog: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.updating {
            return;
        }
        self.updating = true;
        self.refused = None;
        cx.notify();
        w.refresh();
        let request = input.clone();
        let task = Backend::call(cx, move |s| async move { comfy_update(&s, request).await });
        Self::finish(task, w, cx, move |this, r, w, cx| {
            this.updating = false;
            if matches!(r, Ok(UpdateResultDto::NeedsStop)) {
                // Ask again, now for leave to stop ComfyUI.
                input.stop_running = true;
                this.request = Some(input);
                if !from_dialog {
                    this.open_version_dialog(w, cx);
                }
                w.refresh();
            } else {
                this.request = None;
                if let Some(dialog) = this.version_dialog.take().filter(|_| from_dialog) {
                    w.close_dialog_by_id(dialog, cx);
                }
            }
            match r {
                Ok(UpdateResultDto::NeedsStop) => {}
                Ok(UpdateResultDto::Refused { reason, status }) => {
                    this.refused = Some((reason, status))
                }
                Ok(UpdateResultDto::Updated { .. }) => {
                    let message = t(cx, "runtime.versions.updated");
                    toast::success(w, cx, message)
                }
                Err(e) => Self::toast_error(&e, w, cx),
            }
            this.load_versions(w, cx);
            this.runtime.update(cx, |s, cx| s.refresh(cx));
        });
    }
    pub(super) fn version_card(&self, cx: &Context<Self>) -> Card {
        let card = Card::new()
            .title(t(cx, "common.version"))
            .description(t(cx, "runtime.versions.hint"));
        let v = match &self.versions {
            Some(Ok(v)) => v,
            Some(Err(e)) => {
                let page = cx.weak_entity();
                return card.child(
                    ErrorNotice::new("versions-error", error_message(cx, e)).on_retry(
                        move |w, cx| {
                            let _ = page.update(cx, |this, cx| this.load_versions(w, cx));
                        },
                    ),
                );
            }
            None => return card.child(skeleton("versions-loading").h(px(96.)).w_full()),
        };
        let mut body = column(16.).child(tf(
            cx,
            "runtime.versions.current",
            &[("revision", revision(&v.current).into())],
        ));
        if let Some(p) = &v.pending_update {
            let id = p.id.clone();
            let interrupted = tf(
                cx,
                "runtime.versions.interruptedHint",
                &[
                    (
                        "target",
                        p.target_tag
                            .clone()
                            .unwrap_or_else(|| p.target_commit.chars().take(8).collect())
                            .into(),
                    ),
                    ("phase", (&p.phase).into()),
                    (
                        "failure",
                        p.failure
                            .as_ref()
                            .map(|f| format!(": {f}"))
                            .unwrap_or_default()
                            .into(),
                    ),
                ],
            );
            body = body.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(t(cx, "runtime.versions.interrupted"))
                    .child(
                        column(12.).child(interrupted).child(
                            row().child(
                                Button::new("retry-update")
                                    .outline()
                                    .sm()
                                    .label(t(cx, "runtime.versions.retry"))
                                    .disabled(self.updating)
                                    .on_click(cx.listener(move |this, _, w, cx| {
                                        this.update_version(
                                            UpdateInput {
                                                target: LatestRelease,
                                                stop_running: false,
                                                retry: Some(id.clone()),
                                            },
                                            false,
                                            w,
                                            cx,
                                        )
                                    })),
                            ),
                        ),
                    ),
            );
        }
        if let Some((reason, status)) = &self.refused {
            body = body.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(tf(
                        cx,
                        "runtime.versions.refused",
                        &[("reason", reason.into())],
                    ))
                    .child(
                        column(8.).child(t(cx, "runtime.versions.unchanged")).child(
                            div()
                                .id("refused-status")
                                .max_h(px(192.))
                                .rounded(crate::shared::theme::RADIUS_MD)
                                .bg(cx.palette().muted)
                                .p_2()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .line_height(px(16.))
                                .child(status.clone())
                                .scroll_y(),
                        ),
                    ),
            )
        }
        let button = |key: &'static str, label: SharedString, target: UpdateTargetDto| {
            Button::new(key)
                .label(label)
                .disabled(self.updating)
                .on_click(cx.listener(move |this, _, w, cx| this.ask(target.clone(), w, cx)))
        };
        body = body
            .child(
                row()
                    .child(
                        button(
                            "commit",
                            t(cx, "runtime.versions.updateCommit"),
                            LatestCommit,
                        )
                        .outline(),
                    )
                    .child(button(
                        "release",
                        t(cx, "runtime.versions.updateRelease"),
                        LatestRelease,
                    )),
            )
            .child(hint(t(cx, "runtime.versions.branchHint"), cx));
        if !v.tags.is_empty() {
            let weak = cx.weak_entity();
            let select = OptionsSelect::new("tag")
                .w_full()
                .accessibility_label(t(cx, "runtime.versions.releaseTag"))
                .options(
                    v.tags
                        .iter()
                        .map(|s| SelectOption::new(s.clone(), s.clone())),
                )
                .value(self.tag.clone())
                .on_change(move |v, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.tag = v.to_string();
                        cx.notify()
                    });
                });
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap_3()
                    .child(
                        column(6.)
                            .min_w(px(192.))
                            .child(label(t(cx, "runtime.versions.releaseTag")))
                            .child(select),
                    )
                    .child(
                        button(
                            "switch",
                            tf(
                                cx,
                                "runtime.versions.switchTag",
                                &[("tag", (&self.tag).into())],
                            ),
                            Tag {
                                name: self.tag.clone(),
                            },
                        )
                        .outline()
                        .disabled(self.updating || self.tag.is_empty()),
                    ),
            );
        }
        card.child(body.child(hint(t(cx, "runtime.versions.olderHint"), cx)))
    }
}
