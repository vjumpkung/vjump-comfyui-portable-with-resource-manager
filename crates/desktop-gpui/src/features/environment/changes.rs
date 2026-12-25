use super::*;
use PipOperationKindDto::*;

pub(super) fn placeholder(kind: PipOperationKindDto) -> &'static str {
    if kind == Uninstall {
        "package-name"
    } else {
        "package-name==1.2.3"
    }
}

fn can_apply(
    p: &PipPlanDto,
    active: Option<&str>,
    approved: bool,
    attempted: Option<&str>,
    busy: bool,
) -> bool {
    !busy
        && active == Some(p.env_id.as_str())
        && attempted != Some(p.plan_id.as_str())
        && (!p.requires_confirmation || approved)
}

impl EnvironmentPage {
    pub(super) fn deletion(&self, cx: &Context<Self>) -> Card {
        let id = self.delete.read(cx).value();
        let active = active_id(self.status.read(cx));
        let label = t(cx, "environment.delete.id");
        let mut card = Card::new()
            .title(t(cx, "environment.delete.title"))
            .description(t(cx, "environment.delete.hint"))
            .child(
                Alert::new()
                    .icon(Lucide::Info)
                    .title(t(cx, "environment.delete.byId"))
                    .description(t(cx, "environment.delete.idHint")),
            )
            .child(
                Field::new()
                    .label(label.clone())
                    .description(tf(
                        cx,
                        "environment.delete.disclosure",
                        &[("id", active.unwrap_or_default().into())],
                    ))
                    .child(
                        TextInput::new(&self.delete)
                            .accessibility_label(label)
                            .disabled(self.pending)
                            .font_family(MONO_FONT),
                    ),
            )
            .child(
                Button::new("delete-review")
                    .destructive()
                    .label(t(cx, "environment.delete.review"))
                    .self_start()
                    .disabled(!valid_delete(id.trim(), active, self.busy(cx)))
                    .on_click(cx.listener(Self::review_delete)),
            );
        match &self.deleted {
            Some(Ok(())) => card = card.child(t(cx, "environment.delete.success")),
            Some(Err(e)) => {
                card = card.child(ErrorNotice::new("delete-error", error_message(cx, e)))
            }
            None => {}
        }
        card
    }
    fn review_delete(&mut self, _: &gpui_kit::ClickEvent, w: &mut Window, cx: &mut Context<Self>) {
        let id = self.delete.read(cx).value().trim().to_owned();
        let confirm = cx.new(|cx| InputState::new(w, cx));
        cx.subscribe_in(&confirm, w, |_, _, _: &InputEvent, w, _| w.refresh())
            .detach();
        let weak = cx.weak_entity();
        self.deleted = None;
        dialogs::open(w, cx, move |d, _, cx| {
            let Some(page) = weak.upgrade() else { return d };
            let this = page.read(cx);
            let pending = this.pending;
            let disabled = !valid_delete(&id, active_id(this.status.read(cx)), this.busy(cx))
                || confirm.read(cx).value().as_ref() != id.as_str();
            let label = t(cx, "environment.delete.confirmId");
            let target = id.clone();
            let input = confirm.clone();
            let mut body = column(24.)
                .child(
                    div()
                        .line_height(px(20.))
                        .text_color(cx.palette().muted_foreground)
                        .child(t(cx, "environment.delete.confirmHint")),
                )
                .child(
                    Field::new().label(label.clone()).child(
                        TextInput::new(&confirm)
                            .accessibility_label(label)
                            .disabled(pending)
                            .font_family(MONO_FONT),
                    ),
                );
            if let Some(Err(e)) = &this.deleted {
                body = body.child(ErrorNotice::new("delete-failed", error_message(cx, e)))
            }
            let d = d
                .title(tf(
                    cx,
                    "environment.delete.confirmTitle",
                    &[("id", (&id).into())],
                ))
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, _| !pending)
                .close_button(!pending)
                .child(body);
            d.footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel")
                            .outline()
                            .label(t(cx, "common.cancel"))
                            .disabled(pending)
                            .on_click(|_, w, cx| w.close_dialog(cx)),
                    )
                    .child(
                        Button::new("delete")
                            .destructive()
                            .label(t(
                                cx,
                                if pending {
                                    "environment.delete.deleting"
                                } else {
                                    "environment.delete.action"
                                },
                            ))
                            .disabled(disabled)
                            .on_click(move |_, w, cx| {
                                page.update(cx, |this, cx| {
                                    if input.read(cx).value().as_ref() != target.as_str()
                                        || !valid_delete(
                                            &target,
                                            active_id(this.status.read(cx)),
                                            this.busy(cx),
                                        )
                                    {
                                        return;
                                    }
                                    this.pending = true;
                                    w.refresh();
                                    let id = target.clone();
                                    let request = Backend::call(cx, move |s| async move {
                                        env::env_delete(&s, id).await
                                    });
                                    cx.spawn_in(w, async move |this, cx| {
                                        let result = request.await;
                                        let _ = this.update_in(cx, |this, w, cx| {
                                            this.pending = false;
                                            if result.is_ok() {
                                                w.close_dialog(cx);
                                                this.delete
                                                    .update(cx, |i, cx| i.set_value("", w, cx));
                                            }
                                            this.deleted = Some(result);
                                            w.refresh();
                                            cx.notify()
                                        });
                                    })
                                    .detach();
                                });
                            }),
                    ),
            )
        });
    }

    pub(super) fn changes(&self, cx: &Context<Self>) -> Card {
        let busy = self.busy(cx);
        let kind = match self.kind {
            Install => "install",
            Upgrade => "upgrade",
            Uninstall => "uninstall",
        };
        let weak = cx.weak_entity();
        let label = t(
            cx,
            if self.kind == Uninstall {
                "environment.changes.distribution"
            } else {
                "environment.changes.requirement"
            },
        );
        let form = FieldGroup::new()
            .child(
                Field::new()
                    .label(t(cx, "environment.changes.operation"))
                    .child(
                        ToggleGroup::new("operation")
                            .variant(ToggleVariant::Outline)
                            .value(kind)
                            .item("install", t(cx, "common.install"))
                            .item("upgrade", t(cx, "environment.changes.upgrade"))
                            .item("uninstall", t(cx, "common.uninstall"))
                            .disabled(busy)
                            .on_change(move |v, w, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.kind = match v.as_ref() {
                                        "upgrade" => Upgrade,
                                        "uninstall" => Uninstall,
                                        _ => Install,
                                    };
                                    let hint = placeholder(this.kind);
                                    this.spec.update(cx, |i, cx| i.set_placeholder(hint, w, cx));
                                    this.applied = None;
                                    cx.notify()
                                });
                            }),
                    ),
            )
            .child(
                Field::new()
                    .label(label.clone())
                    .description(t(cx, "environment.changes.requirementHint"))
                    .child(
                        TextInput::new(&self.spec)
                            .accessibility_label(label)
                            .disabled(busy),
                    ),
            );
        let mut card = Card::new()
            .title(t(cx, "environment.changes.title"))
            .description(t(cx, "environment.changes.hint"))
            .child(form)
            .child(
                Button::new("preview")
                    .label(t(
                        cx,
                        if self.pending {
                            "environment.changes.resolving"
                        } else {
                            "environment.changes.preview"
                        },
                    ))
                    .self_start()
                    .disabled(busy || self.spec.read(cx).value().trim().is_empty())
                    .on_click(cx.listener(|this, _, w, cx| this.preview(w, cx))),
            );
        match &self.applied {
            Some(Err(e)) => card = card.child(ErrorNotice::new("pip-error", error_message(cx, e))),
            Some(Ok(state)) => {
                let ok = *state == EnvStateDto::Verified;
                let (alert, ink) = if ok {
                    (Alert::new(), cx.palette().muted_foreground)
                } else {
                    (Alert::destructive(), cx.palette().destructive_ink)
                };
                card = card.child(
                    alert
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(t(cx, "environment.changes.finished"))
                                .child(StatusBadge::new(state_key(*state))),
                        )
                        .child(div().text_color(ink).child(t(
                            cx,
                            if ok {
                                "environment.changes.verified"
                            } else {
                                "environment.changes.repair"
                            },
                        ))),
                )
            }
            None => {}
        }
        card
    }
    fn preview(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        let op = PipOperationDto {
            kind: self.kind,
            specs: vec![self.spec.read(cx).value().trim().to_owned()],
        };
        self.pending = true;
        self.approved = false;
        self.applied = None;
        cx.notify();
        let request = Backend::call(
            cx,
            move |s| async move { env::env_pip_preview(&s, op).await },
        );
        cx.spawn_in(w, async move |this, cx| {
            let result = request.await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.pending = false;
                cx.notify();
                match result {
                    Err(e) => this.applied = Some(Err(e)),
                    Ok(plan) => this.review(plan, w, cx),
                }
            });
        })
        .detach();
    }
    fn review(&self, plan: PipPlanDto, w: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        dialogs::open(w, cx, move |d, _, cx| {
            let Some(page) = weak.upgrade() else { return d };
            let this = page.read(cx);
            let pending = this.pending;
            let active = active_id(this.status.read(cx));
            let enabled = can_apply(
                &plan,
                active,
                this.approved,
                this.attempted.as_deref(),
                this.busy(cx),
            );
            let op = t(
                cx,
                match plan.operation.kind {
                    Install => "environment.changes.installLower",
                    Upgrade => "environment.changes.upgradeLower",
                    Uninstall => "environment.changes.uninstallLower",
                },
            );
            let resolution = t(
                cx,
                match plan.resolution {
                    PlanResolutionDto::Constrained => "environment.changes.constrained",
                    PlanResolutionDto::Unconstrained => "environment.changes.unconstrained",
                    PlanResolutionDto::Removal => "environment.changes.removal",
                },
            );
            let lines = |lines: Vec<String>| {
                column(0.)
                    .font_family(MONO_FONT)
                    .text_xs()
                    .line_height(px(16.))
                    .children(lines.iter().map(|line| wrap_anywhere(line)))
            };
            let mut body = column(24.)
                .child(
                    div()
                        .text_color(cx.palette().muted_foreground)
                        .child(t(cx, "environment.changes.planHint")),
                )
                .child(lines(vec![
                    tf(
                        cx,
                        "environment.changes.planIdentity",
                        &[
                            ("envId", (&plan.env_id).into()),
                            ("planId", (&plan.plan_id).into()),
                        ],
                    )
                    .to_string(),
                    tf(
                        cx,
                        "environment.changes.planOperation",
                        &[
                            ("operation", op.into()),
                            ("specs", plan.operation.specs.join(", ").into()),
                            ("resolution", resolution.into()),
                        ],
                    )
                    .to_string(),
                ]));
            let list = |title, empty, items: &[PackageDto]| {
                column(0.)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(t(cx, title)))
                    .child(lines(
                        items
                            .iter()
                            .map(|p| format!("{} {}", p.name, p.version))
                            .collect(),
                    ))
                    .when(items.is_empty(), |d| d.child(t(cx, empty)))
            };
            body = body.child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_4()
                    .child(list(
                        "environment.changes.installs",
                        "environment.changes.noInstalls",
                        &plan.installs,
                    ))
                    .child(list(
                        "environment.changes.removals",
                        "environment.changes.noRemovals",
                        &plan.removals,
                    )),
            );
            if plan.requires_confirmation {
                let handle = weak.clone();
                let absent = t(cx, "environment.changes.absent").to_string();
                let removed = t(cx, "environment.changes.removed").to_string();
                let changes = plan
                    .protected_changes
                    .iter()
                    .map(|c| {
                        format!(
                            "{}: {} → {}",
                            c.name,
                            c.from.as_deref().unwrap_or(&absent),
                            c.to.as_deref().unwrap_or(&removed)
                        )
                    })
                    .collect();
                body = body.child(
                    Alert::destructive()
                        .title(t(cx, "environment.changes.protectedTitle"))
                        .child(
                            column(8.)
                                .child(t(cx, "environment.changes.protectedHint"))
                                .child(lines(changes))
                                .child(
                                    Checkbox::new("approve")
                                        .checked(this.approved)
                                        .label(t(cx, "environment.changes.approve"))
                                        .disabled(pending)
                                        .on_change(move |v, _, w, cx| {
                                            let _ = handle.update(cx, |this, cx| {
                                                this.approved = v;
                                                w.refresh();
                                                cx.notify()
                                            });
                                        }),
                                ),
                        ),
                );
            }
            if active != Some(plan.env_id.as_str()) {
                body = body.child(t(cx, "environment.changes.envChanged"))
            }
            if let Some(Err(e)) = &this.applied {
                body = body.child(ErrorNotice::new("apply-error", error_message(cx, e)))
            }
            if !pending && this.attempted.as_ref() == Some(&plan.plan_id) {
                body = body.child(t(cx, "environment.changes.freshPreview"))
            }
            let button = Button::new("apply");
            let button = if plan.operation.kind == Uninstall {
                button.destructive()
            } else {
                button
            };
            let p = plan.clone();
            d.w(px(672.))
                .title(t(cx, "environment.changes.review"))
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, _| !pending)
                .close_button(!pending)
                .child(body)
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("close")
                                .outline()
                                .disabled(pending)
                                .label(t(cx, "environment.changes.close"))
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            button
                                .label(t(
                                    cx,
                                    if pending {
                                        "environment.changes.applying"
                                    } else {
                                        "environment.changes.apply"
                                    },
                                ))
                                .disabled(!enabled)
                                .on_click(move |_, w, cx| {
                                    page.update(cx, |this, cx| this.apply(&p, w, cx))
                                }),
                        ),
                )
        });
    }
    fn apply(&mut self, p: &PipPlanDto, w: &mut Window, cx: &mut Context<Self>) {
        if !can_apply(
            p,
            active_id(self.status.read(cx)),
            self.approved,
            self.attempted.as_deref(),
            self.busy(cx),
        ) {
            return;
        }
        self.pending = true;
        self.attempted = Some(p.plan_id.clone());
        w.refresh();
        let input = PipApplyInput {
            plan_id: p.plan_id.clone(),
            confirmed_changes: if p.requires_confirmation {
                p.protected_changes.clone()
            } else {
                vec![]
            },
        };
        let request = Backend::call(
            cx,
            move |s| async move { env::env_pip_apply(&s, input).await },
        );
        cx.spawn_in(w, async move |this, cx| {
            let result = request.await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.pending = false;
                if result.is_ok() {
                    w.close_dialog(cx)
                }
                this.applied = Some(result.map(|r| r.env_state));
                this.status.update(cx, |s, cx| s.refresh(cx));
                this.reload(true, cx);
                w.refresh();
            });
        })
        .detach();
    }
}
#[test]
fn protected_plan_requires_current_environment_approval_and_fresh_id() {
    let p = PipPlanDto {
        plan_id: "plan".into(),
        env_id: "env".into(),
        operation: PipOperationDto {
            kind: Install,
            specs: vec!["torch".into()],
        },
        resolution: PlanResolutionDto::Unconstrained,
        installs: vec![],
        removals: vec![],
        protected_changes: vec![],
        requires_confirmation: true,
    };
    assert!(can_apply(&p, Some("env"), true, None, false));
    assert!(!can_apply(&p, Some("env"), false, None, false));
    assert!(!can_apply(&p, Some("other"), true, None, false));
    assert!(!can_apply(&p, Some("env"), true, Some("plan"), false));
    assert!(!can_apply(&p, Some("env"), true, None, true));
}
