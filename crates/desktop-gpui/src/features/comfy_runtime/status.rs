//! The status card of `comfy-page.tsx`, the lifecycle buttons and the port conflict dialog.
use super::*;

/// Whether Start is refused. A pending stop does not count: Start is offered again as soon
/// as the process is gone, before the stop command has answered.
pub(super) fn start_disabled(pending: PendingActions, life: Option<LifecycleDto>) -> bool {
    pending.start || pending.restart || matches!(life, None | Some(LifecycleDto::Stopping))
}

/// One `dt`/`dd` pair, label column 128px.
fn detail(label: SharedString, value: String, mono: bool, cx: &App) -> Div {
    let text = div().flex_1().min_w_0();
    let text = if mono {
        // Two pixels down sets the 12px text on the label's baseline.
        text.pt(px(2.))
            .font_family(MONO_FONT)
            .text_xs()
            .line_height(px(16.))
    } else {
        text.line_height(px(20.))
    };
    div()
        .flex()
        .items_start()
        .gap_4()
        .child(
            div()
                .w(px(128.))
                .flex_shrink_0()
                .type_label()
                .text_color(cx.palette().muted_foreground)
                .child(label),
        )
        .child(text.child(value))
}

impl ComfyPage {
    fn start(&mut self, restart: bool, w: &mut Window, cx: &mut Context<Self>) {
        let task = self.runtime.update(
            cx,
            |s, cx| if restart { s.restart(cx) } else { s.start(cx) },
        );
        Self::finish(task, w, cx, |this, r, w, cx| this.started(r, w, cx));
    }
    fn started(
        &mut self,
        result: Response<StartResultDto>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Err(e) => Self::toast_error(&e, w, cx),
            Ok(StartResultDto::Started { .. }) => {}
            Ok(StartResultDto::PortConflict {
                requested,
                suggested,
            }) => self.open_conflict(requested, suggested, w, cx),
        }
    }
    pub(super) fn open_conflict(
        &mut self,
        requested: u16,
        suggested: Option<u16>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = cx.weak_entity();
        let title = tf(cx, "runtime.portInUse", &[("port", requested.into())]);
        let body = match suggested {
            Some(port) => tf(
                cx,
                "runtime.portSuggestion",
                &[("requested", requested.into()), ("suggested", port.into())],
            ),
            None => tf(cx, "runtime.noFreePort", &[("port", requested.into())]),
        };
        self.conflict_dialog = Some(dialogs::open(w, cx, move |d, _, cx| {
            let pending = page.upgrade().is_some_and(|p| p.read(cx).accepting);
            let mut footer = DialogFooter::new().child(
                Button::new("cancel")
                    .outline()
                    .label(t(cx, "common.cancel"))
                    .disabled(pending)
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            );
            if let Some(port) = suggested {
                let page = page.clone();
                footer = footer.child(
                    Button::new("use-port")
                        .label(tf(cx, "runtime.usePort", &[("port", port.into())]))
                        .disabled(pending)
                        .on_click(move |_, w, cx| {
                            let _ = page.update(cx, |this, cx| this.accept_port(port, w, cx));
                        }),
                );
            }
            d.title(title.clone())
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, _, _| !pending)
                .close_button(!pending)
                .child(
                    div()
                        .line_height(px(20.))
                        .text_color(cx.palette().muted_foreground)
                        .child(body.clone()),
                )
                .footer(footer)
        }));
    }
    /// Saves the suggested port and starts on it; the dialog stays until both have answered.
    fn accept_port(&mut self, port: u16, w: &mut Window, cx: &mut Context<Self>) {
        if self.accepting {
            return;
        }
        self.accepting = true;
        cx.notify();
        w.refresh();
        let task = Backend::call(cx, move |s| async move {
            let mut o = comfy_get_launch_options(&s).await?;
            o.port = port;
            comfy_set_launch_options(&s, o).await
        });
        Self::finish(task, w, cx, |this, r, w, cx| match r {
            Err(e) => {
                this.end_accept(w, cx);
                this.runtime.update(cx, |s, cx| s.refresh(cx));
                Self::toast_error(&e, w, cx)
            }
            Ok(o) => {
                this.options(Ok(o), w, cx);
                let task = this.runtime.update(cx, |s, cx| s.start(cx));
                Self::finish(task, w, cx, |this, r, w, cx| {
                    this.end_accept(w, cx);
                    this.started(r, w, cx)
                });
            }
        });
    }
    fn end_accept(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.accepting = false;
        if let Some(dialog) = self.conflict_dialog.take() {
            w.close_dialog_by_id(dialog, cx);
        }
    }
    fn controls(&self, cx: &Context<Self>) -> Div {
        let runtime = self.runtime.read(cx);
        let life = runtime.status().map(|s| s.lifecycle);
        let pending = runtime.pending();
        let stopping = life == Some(LifecycleDto::Stopping);
        let start = if matches!(life, Some(LifecycleDto::Starting | LifecycleDto::Running)) {
            Button::new("stop")
                .outline()
                .icon(Lucide::Square)
                .label(t(cx, "common.stop"))
                .disabled(pending.stop || stopping)
                .on_click(cx.listener(|this, _, w, cx| {
                    let task = this.runtime.update(cx, |s, cx| s.stop(cx));
                    Self::finish(task, w, cx, |_, r, w, cx| {
                        if let Err(e) = r {
                            Self::toast_error(&e, w, cx)
                        }
                    })
                }))
        } else {
            Button::new("start")
                .icon(Lucide::Play)
                .label(t(
                    cx,
                    if life == Some(LifecycleDto::Crashed) {
                        "runtime.retryStart"
                    } else {
                        "common.start"
                    },
                ))
                .loading(pending.start || self.accepting)
                .disabled(start_disabled(pending, life) || self.accepting)
                .on_click(cx.listener(|this, _, w, cx| this.start(false, w, cx)))
        };
        let open = |index: usize, key: &'static str| {
            Button::new(key)
                .outline()
                .icon(Lucide::ExternalLink)
                .label(t(cx, key))
                .disabled(self.opening[index] || life != Some(LifecycleDto::Running))
                .on_click(cx.listener(move |this, _, w, cx| this.open(index, w, cx)))
        };
        row()
            .child(start)
            .child(
                Button::new("restart")
                    .outline()
                    .icon(Lucide::RotateCw)
                    .label(t(cx, "common.restart"))
                    .loading(pending.restart || self.accepting)
                    .disabled(
                        pending.any()
                            || self.accepting
                            || matches!(
                                life,
                                None | Some(LifecycleDto::Stopping | LifecycleDto::Starting)
                            ),
                    )
                    .on_click(cx.listener(|this, _, w, cx| this.start(true, w, cx))),
            )
            .child(open(0, "runtime.open"))
            .child(open(1, "runtime.openBrowser"))
    }
    pub(super) fn status_card(&self, cx: &Context<Self>) -> Card {
        let status = self.runtime.read(cx).status();
        let life = status.map(|s| s.lifecycle);
        let mut body = column(16.);
        if let Some(f) = status
            .and_then(|s| s.failure.as_ref())
            .filter(|_| life == Some(LifecycleDto::Crashed))
        {
            use RuntimeFailureKindDto::*;
            let key = match f.kind {
                Spawn => "runtime.failure.spawn",
                ExitBeforeReady => "runtime.failure.exitBeforeReady",
                ReadinessTimeout => "runtime.failure.timeout",
                UnexpectedExit => "runtime.failure.unexpectedExit",
                Termination => "runtime.failure.termination",
                Cancelled => "runtime.failure.cancelled",
                Persistence => "runtime.failure.persistence",
            };
            let exit = f.exit_code.map(|code| {
                tf(cx, "runtime.failure.exitCode", &[("code", code.into())]).to_string()
            });
            body = body.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(t(cx, key))
                    .child(
                        column(8.)
                            .child(format!("{}{}", f.message, exit.unwrap_or_default()))
                            .child(t(cx, "runtime.failure.hint")),
                    ),
            )
        }
        if let Some(recovery) = status.and_then(|s| s.recovery.clone()) {
            body = body.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(t(cx, "runtime.recovery"))
                    .description(recovery),
            )
        }
        if let Some(status) = status {
            let session = status.session.as_ref();
            let address = status.origin.clone().or_else(|| {
                session.map(|s| {
                    tf(
                        cx,
                        if s.options.listen_lan {
                            "runtime.portAll"
                        } else {
                            "runtime.port"
                        },
                        &[("port", s.options.port.into())],
                    )
                    .to_string()
                })
            });
            let dash = || "-".to_owned();
            body = body.child(
                column(8.)
                    .child(detail(
                        t(cx, "runtime.address"),
                        address.unwrap_or_else(dash),
                        true,
                        cx,
                    ))
                    .child(detail(
                        t(cx, "runtime.process"),
                        session
                            .and_then(|s| s.pid)
                            .map(|p| p.to_string())
                            .unwrap_or_else(dash),
                        false,
                        cx,
                    ))
                    .child(detail(
                        t(cx, "common.version"),
                        session
                            .map(|s| versions::revision(&s.revision))
                            .unwrap_or_else(dash),
                        true,
                        cx,
                    ))
                    .child(detail(
                        t(cx, "runtime.started"),
                        session.map(|s| s.started_at.clone()).unwrap_or_else(dash),
                        false,
                        cx,
                    )),
            );
        }
        let description = status
            .and_then(|s| s.pending_operation.clone())
            .map(SharedString::from)
            .unwrap_or_else(|| t(cx, "runtime.statusHint"));
        // The badge sits beside the title, so the header is composed here.
        let header = column(4.)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .text_size(px(20.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(t(cx, "common.status"))
                    .child(lifecycle_badge(cx, life)),
            )
            .child(
                div()
                    .text_color(cx.palette().muted_foreground)
                    .child(description),
            );
        Card::new()
            .header(header)
            .child(body.child(self.controls(cx)))
    }
}
