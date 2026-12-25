//! The markup of `run-progress.tsx`: the progress card, the log card and the review.

use super::*;

fn step_label(cx: &App, s: &StepDto) -> SharedString {
    t(
        cx,
        match s.step.as_str() {
            "preflight" => "setup.steps.preflight",
            "tools" => "setup.steps.tools",
            "python_venv" => "setup.steps.pythonVenv",
            "seed" => "setup.steps.seed",
            "clone_comfyui" => "setup.steps.cloneComfyui",
            "install_torch" => "setup.steps.installTorch",
            "verify_torch" => "setup.steps.verifyTorch",
            "triton" => "setup.steps.triton",
            "accelerators" => "setup.steps.accelerators",
            "comfy_requirements" => "setup.steps.comfyRequirements",
            "manager" => "setup.installManager",
            "curated_nodes" => "setup.steps.curatedNodes",
            "final_verify" => "setup.steps.finalVerify",
            "cache_clean" => "setup.steps.cacheClean",
            _ => return s.label.clone().into(),
        },
    )
}

/// `text-xs tabular-nums`.
fn count_line(text: impl Into<SharedString>) -> Div {
    div().text_xs().line_height(px(16.)).child(text.into())
}

fn step_row(cx: &App, s: &StepDto) -> Div {
    let policy = t(
        cx,
        match s.policy {
            StepPolicyDto::Required => "setup.run.required",
            StepPolicyDto::Optional => "setup.run.optional",
            StepPolicyDto::BestEffort => "setup.run.bestEffort",
        },
    );
    let mut detail = tf(
        cx,
        "setup.run.attempt",
        &[
            ("policy", TranslationValue::from(policy)),
            ("attempts", TranslationValue::from(s.attempts)),
        ],
    )
    .to_string();
    if let Some(m) = &s.message {
        detail.push_str(&format!(" · {m}"))
    }
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(3.))
                        .child(count_line(format!("{}.", s.number)))
                        .child(step_label(cx, s)),
                )
                .child(count_line(detail).text_color(cx.palette().muted_foreground)),
        )
        .child(StatusBadge::new(format!("{:?}", s.status).to_lowercase()))
}

fn curated_section(cx: &App, run: &RunSnapshotDto) -> AnyElement {
    div()
        .id("setup-curated-progress")
        .role(Role::Group)
        .aria_label(without_breaks(&t(cx, "setup.run.curatedProgress")))
        .test_support()
        .flex()
        .flex_col()
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(t(cx, "setup.curatedNodes")),
        )
        .child(column().gap_3().children(run.curated.iter().map(|n| {
            column()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(5.))
                        .child(mono_text(n.id.clone()))
                        .child(StatusBadge::new(format!("{:?}", n.status).to_lowercase())),
                )
                .children(n.message.clone().map(|message| div().child(message)))
        })))
        .into_any_element()
}

fn failure_alert(cx: &App, f: &StepFailureDto) -> Alert {
    let na = t(cx, "common.notAvailable").to_string();
    let command = tf(
        cx,
        "setup.run.command",
        &[
            (
                "command",
                TranslationValue::from(f.command.as_ref().unwrap_or(&na)),
            ),
            (
                "code",
                TranslationValue::from(f.exit_code.map_or_else(|| na.clone(), |v| v.to_string())),
            ),
        ],
    );
    let mut details = column()
        .gap_2()
        .child(div().child(f.message.clone()))
        .child(mono_text(command));
    if !f.tail.is_empty() {
        details = details.child(
            div()
                .id("setup-failure-tail")
                .max_h(px(192.))
                .font_family(MONO_FONT)
                .text_xs()
                .line_height(px(16.))
                .child(f.tail.join("\n"))
                .scroll_y(),
        )
    }
    Alert::destructive()
        .title(tf(
            cx,
            "setup.run.stepFailed",
            &[("step", TranslationValue::from(&f.step))],
        ))
        .child(details)
}

impl Run {
    /// The consent the failure asks for, ticked only for exactly that run, source and commit.
    fn consent_alert(&self, r: &RunSnapshotDto, c: &ConsentDto, cx: &mut Context<Self>) -> Alert {
        let consent = consent_key(r);
        let approved = consent == self.consent;
        let weak = cx.weak_entity();
        Alert::new()
            .title(t(cx, "setup.run.managerSourceConsent"))
            .child(
                column()
                    .gap_2()
                    .text_color(cx.palette().muted_foreground)
                    .child(div().child(t(cx, "setup.run.managerSourceHint")))
                    .child(
                        column()
                            .font_family(MONO_FONT)
                            .child(div().child(c.source.clone()))
                            .child(div().child(c.commit.clone())),
                    )
                    .child(check_row(
                        "manager-consent",
                        t(cx, "setup.run.trustCommit"),
                        approved,
                        false,
                        move |yes, _, cx| {
                            let _ = weak.update(cx, |v, cx| {
                                v.consent = if yes { consent.clone() } else { None };
                                cx.notify()
                            });
                        },
                    )),
            )
    }

    fn buttons(&self, r: &RunSnapshotDto, cx: &mut Context<Self>) -> Div {
        let busy = matches!(r.status, RunStatusDto::Registered | RunStatusDto::Running);
        let retryable = matches!(r.status, RunStatusDto::Failed | RunStatusDto::Interrupted);
        let live = retryable && !r.curated_reviews.is_empty();
        let consent = consent_key(r);
        let blocked = consent.is_some() && consent != self.consent;
        let mut buttons = div().flex().flex_wrap().gap_2();
        if live {
            buttons = buttons.child(
                Button::new("review-plans")
                    .outline()
                    .label(t(cx, "setup.run.reviewPlans"))
                    .disabled(self.pending)
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.closed = false;
                        cx.notify()
                    })),
            )
        }
        if retryable {
            let snapshot = r.clone();
            buttons = buttons.child(
                Button::new("retry")
                    .label(t(cx, "setup.run.retry"))
                    .disabled(self.pending || blocked || (live && self.decisions.is_none()))
                    .on_click(cx.listener(move |v, _, w, cx| {
                        v.retry(&snapshot, v.decisions.clone().unwrap_or_default(), w, cx)
                    })),
            )
        }
        if can_skip(r) {
            let id = r.id.clone();
            let step = r
                .failure
                .as_ref()
                .map(|f| f.step.clone())
                .unwrap_or_default();
            buttons = buttons.child(
                Button::new("skip")
                    .outline()
                    .label(t(cx, "setup.run.skipOptional"))
                    .disabled(self.pending)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if status(cx).run.is_some_and(|r| {
                            r.id == id && can_skip(&r) && r.failure.is_some_and(|f| f.step == step)
                        }) {
                            v.start(
                                SetupActionDto::SkipStep {
                                    run_id: id.clone(),
                                    step: step.clone(),
                                },
                                w,
                                cx,
                            )
                        }
                    })),
            )
        }
        if busy || retryable {
            let id = r.id.clone();
            let stopping = busy && (self.cancelled || self.cancelling || r.cancel_requested);
            buttons = buttons.child(
                Button::new("abort")
                    .destructive()
                    .disabled(self.pending || stopping)
                    .label(t(
                        cx,
                        if stopping {
                            "setup.run.cancelling"
                        } else {
                            "setup.run.abort"
                        },
                    ))
                    .on_click(cx.listener(move |v, _, w, cx| v.cancel(id.clone(), w, cx))),
            )
        }
        buttons = buttons.child(
            action(
                "reconnect",
                t(cx, "setup.run.reconnect"),
                self.refresh.clone(),
            )
            .icon(Lucide::RefreshCw),
        );
        if !busy && let Some(done) = &self.done {
            buttons = buttons.child(
                action(
                    "done",
                    t(
                        cx,
                        if r.status == RunStatusDto::Succeeded {
                            "common.continue"
                        } else {
                            "setup.run.backEnvironment"
                        },
                    ),
                    done.clone(),
                )
                .icon(Lucide::Check)
                .disabled(self.pending),
            )
        }
        buttons
    }

    fn review(&mut self, r: RunSnapshotDto, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let commit = cx.weak_entity();
        let close = commit.clone();
        let cancel = commit.clone();
        let id = r.id.clone();
        let props = CuratedReviewProps {
            plans: r.curated_reviews.clone(),
            busy: self.pending,
            notice: self
                .error
                .as_ref()
                .or(self.cancel_error.as_ref())
                .map(|e| error_message(cx, e)),
            on_commit: Rc::new(move |items, w, cx| {
                let _ = commit.update(cx, |v, cx| v.retry(&r, items, w, cx));
            }),
            on_close: Rc::new(move |_, cx| {
                let _ = close.update(cx, |v, cx| {
                    v.closed = true;
                    cx.notify()
                });
            }),
            on_cancel: Some(Rc::new(move |w, cx| {
                let _ = cancel.update(cx, |v, cx| v.cancel(id.clone(), w, cx));
            })),
        };
        (self.review)(props, w, cx)
    }
}

impl Render for Run {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(r) = status(cx).run.filter(|r| Some(&r.id) == self.id.as_ref()) else {
            return column().child(status_line("setup-run-loading", t(cx, "setup.run.loading")));
        };
        let retryable = matches!(r.status, RunStatusDto::Failed | RunStatusDto::Interrupted);
        let live = retryable && !r.curated_reviews.is_empty();
        let key = (
            r.id.clone(),
            r.curated_reviews
                .iter()
                .map(|p| (p.id.clone(), p.binding.clone()))
                .collect(),
        );
        if self.reviews.as_ref() != Some(&key) {
            self.reviews = Some(key);
            self.closed = false;
            self.decisions = None;
        }
        let count = r
            .steps
            .iter()
            .filter(|s| {
                matches!(
                    s.status,
                    StepStatusDto::Succeeded | StepStatusDto::Skipped | StepStatusDto::Warning
                )
            })
            .count();
        let header = column()
            .gap_1()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(20.))
                            .line_height(px(28.))
                            .child(t(cx, "setup.run.progress")),
                    )
                    .child(StatusBadge::new(format!("{:?}", r.status).to_lowercase())),
            )
            .child(div().text_color(cx.palette().muted_foreground).child(tf(
                cx,
                "setup.run.description",
                &[
                    ("id", TranslationValue::from(&r.id)),
                    ("target", TranslationValue::from(&r.target_env_id)),
                ],
            )));
        let mut body = Vec::new();
        body.push(
            Progress::new(
                "setup-progress",
                100. * count as f32 / r.steps.len().max(1) as f32,
            )
            .accessibility_label(without_breaks(&t(cx, "setup.run.completedLabel")))
            .into_any_element(),
        );
        body.push(
            count_line(tf(
                cx,
                "setup.run.stepsComplete",
                &[
                    ("count", TranslationValue::from(count)),
                    ("total", TranslationValue::from(r.steps.len())),
                ],
            ))
            .into_any_element(),
        );
        if let Some((run, step, done, total)) = &self.progress
            && run == &r.id
        {
            body.push(
                count_line(format!(
                    "{step}: {} / {}",
                    bytes(cx, Some(*done)),
                    bytes(cx, *total)
                ))
                .into_any_element(),
            )
        }
        body.push(
            column()
                .gap_3()
                .children(r.steps.iter().map(|s| step_row(cx, s)))
                .into_any_element(),
        );
        if !r.curated.is_empty() {
            body.push(curated_section(cx, &r))
        }
        if let Some(f) = &r.failure {
            body.push(failure_alert(cx, f).into_any_element());
            if let Some(c) = &f.consent {
                body.push(self.consent_alert(&r, c, cx).into_any_element())
            }
        }
        if self.finished == Some(RunOutcomeDto::Error) {
            body.push(
                Alert::destructive()
                    .title(t(cx, "setup.run.workflowError"))
                    .description(t(cx, "setup.run.workflowErrorHint"))
                    .into_any_element(),
            )
        }
        if let Some(e) = &self.error {
            body.push(notice("setup-run-error", e, cx).into_any_element())
        }
        if let Some(e) = &self.cancel_error {
            body.push(notice("setup-cancel-error", e, cx).into_any_element())
        }
        let curated_pause = retryable
            && r.failure
                .as_ref()
                .is_some_and(|f| f.step == "curated_nodes");
        if curated_pause && !live {
            body.push(
                Alert::new()
                    .title(t(cx, "setup.run.freshReviews"))
                    .description(t(cx, "setup.run.freshReviewsHint"))
                    .into_any_element(),
            )
        }
        body.push(self.buttons(&r, cx).into_any_element());
        if r.status == RunStatusDto::Cancelled {
            body.push(status_line(
                "setup-run-cancelled",
                t(cx, "setup.run.cancelledHint"),
            ))
        }
        if r.status == RunStatusDto::Succeeded {
            body.push(status_line(
                "setup-run-verified",
                t(cx, "setup.run.verified"),
            ));
            if r.mode == SetupModeDto::FirstRun {
                body.push(status_line(
                    "setup-run-restarting",
                    t(cx, "setup.run.restarting"),
                ))
            }
        }
        if self.dirty {
            self.dirty = false;
            self.log.update(cx, |log, cx| {
                log.set_lines(&self.lines, Some(self.total), w, cx)
            })
        }
        let mut view = column()
            .gap_6()
            .child(Card::new().header(header).children(body))
            .child(
                Card::new()
                    .title(t(cx, "setup.run.log"))
                    .description(t(cx, "setup.run.logHint"))
                    .child(self.log.clone()),
            );
        if live && !self.closed {
            view = view.child(self.review(r, w, cx))
        }
        view
    }
}
