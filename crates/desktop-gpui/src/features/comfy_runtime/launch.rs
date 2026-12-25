//! `launch-options.tsx`: the saved launch options, applied at the next start.
use super::*;
fn port(text: &str) -> Option<u16> {
    let text = text.trim();
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse::<u16>().ok())
        .flatten()
        .filter(|p| *p > 0)
}
fn args(text: &str) -> Vec<String> {
    text.lines()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .collect()
}
/// A label, control, error and hint, 6px apart.
fn field(label_text: SharedString, control: impl IntoElement) -> Div {
    column(6.).child(label(label_text)).child(control)
}
impl ComfyPage {
    pub(super) fn options(
        &mut self,
        r: Response<LaunchOptionsDto>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Ok(o) = &r {
            self.port
                .update(cx, |i, cx| i.set_value(o.port.to_string(), w, cx));
            self.args
                .update(cx, |i, cx| i.set_value(o.extra_args.join("\n"), w, cx));
            self.lan = o.listen_lan;
            self.ack = None;
            self.port_invalid = false;
        }
        self.draft = Some(r)
    }
    pub(super) fn load_options(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let task = Backend::call(cx, |s| async move { comfy_get_launch_options(&s).await });
        Self::finish(task, w, cx, |this, r, w, cx| {
            if !matches!(this.draft, Some(Ok(_))) {
                this.options(r, w, cx)
            }
        });
    }
    /// Unticking also withdraws the acknowledgement, so ticking again asks again.
    fn set_listen_lan(&mut self, listen: bool) {
        if let Some(Ok(o)) = &mut self.draft {
            o.listen_lan = listen
        }
        if !listen {
            self.ack = None
        }
    }
    fn blocked(&self, o: &LaunchOptionsDto, cx: &App) -> bool {
        o.listen_lan
            && !self.lan
            && !self.ack.unwrap_or_else(|| {
                self.settings
                    .read(cx)
                    .data()
                    .is_some_and(|s| s.skip_security_confirmations)
            })
    }
    pub(super) fn save_launch(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(mut o)) = self.draft.clone() else {
            return;
        };
        if self.saving || self.blocked(&o, cx) {
            return;
        }
        let Some(p) = port(&self.port.read(cx).value()) else {
            self.port_invalid = true;
            cx.notify();
            return;
        };
        self.port_invalid = false;
        o.port = p;
        o.extra_args = args(&self.args.read(cx).value());
        self.saving = true;
        cx.notify();
        let task = Backend::call(
            cx,
            move |s| async move { comfy_set_launch_options(&s, o).await },
        );
        Self::finish(task, w, cx, |this, r, w, cx| {
            this.saving = false;
            match r {
                Ok(o) => {
                    this.options(Ok(o), w, cx);
                    let message = t(cx, "runtime.launch.saved");
                    toast::success(w, cx, message)
                }
                Err(e) => Self::toast_error(&e, w, cx),
            }
        });
    }
    pub(super) fn launch(&self, session: Option<&SessionDto>, cx: &Context<Self>) -> Card {
        let card = Card::new()
            .title(t(cx, "runtime.launch.title"))
            .description(t(cx, "runtime.launch.hint"));
        let o = match &self.draft {
            Some(Ok(o)) => o,
            Some(Err(e)) => {
                let page = cx.weak_entity();
                return card.child(
                    ErrorNotice::new("launch-error", error_message(cx, e)).on_retry(
                        move |w, cx| {
                            let _ = page.update(cx, |this, cx| this.load_options(w, cx));
                        },
                    ),
                );
            }
            None => return card.child(skeleton("launch-loading").h(px(192.)).w_full()),
        };
        let mut body = column(16.);
        if let Some(s) = session {
            body = body.child(hint(
                tf(
                    cx,
                    if s.options.listen_lan {
                        "runtime.launch.activeAll"
                    } else {
                        "runtime.launch.activeLoopback"
                    },
                    &[("port", s.options.port.into())],
                ),
                cx,
            ))
        }
        macro_rules! select {
            ($field:ident, $key:literal, $ty:ident, $($variant:ident => $label:literal),+) => {{
                let page = cx.weak_entity();
                let value = match o.$field { $($ty::$variant => stringify!($variant)),+ };
                OptionsSelect::new($key)
                    .w_full()
                    .accessibility_label(t(cx, $key))
                    .value(value)
                    .disabled(self.saving)
                    .options([$(SelectOption::new(stringify!($variant), t(cx, $label))),+])
                    .on_change(move |v, _, cx| {
                        let _ = page.update(cx, |this, cx| {
                            if let Some(Ok(o)) = &mut this.draft {
                                o.$field = match v.as_ref() {
                                    $(stringify!($variant) => $ty::$variant,)+
                                    _ => return,
                                };
                                cx.notify()
                            }
                        });
                    })
            }};
        }
        let mut port_field = field(
            t(cx, "runtime.launch.port"),
            TextInput::new(&self.port)
                .disabled(self.saving)
                .invalid(self.port_invalid)
                .accessibility_label(t(cx, "runtime.launch.port")),
        );
        if self.port_invalid {
            port_field = port_field.child(
                hint(t(cx, "runtime.launch.portError"), cx)
                    .text_color(cx.palette().destructive_ink),
            )
        }
        body = body.child(
            div()
                .grid()
                .grid_cols(2)
                .gap_4()
                .child(port_field.child(hint(t(cx, "runtime.launch.portHint"), cx)))
                .child(field(
                    t(cx, "runtime.launch.vram"),
                    select!(vram, "runtime.launch.vram", VramModeDto,
                        Auto => "runtime.launch.automatic", Low => "runtime.launch.lowVram",
                        High => "runtime.launch.highVram", NoVram => "runtime.launch.noVram"),
                ))
                .child(
                    field(
                        t(cx, "runtime.launch.attention"),
                        select!(attention, "runtime.launch.attention", AttentionDto,
                            Default => "runtime.launch.default", Sage => "runtime.launch.sage",
                            Flash => "runtime.launch.flash", Pytorch => "runtime.launch.pytorch",
                            Split => "runtime.launch.split", Quad => "runtime.launch.quad"),
                    )
                    .child(hint(t(cx, "runtime.launch.attentionHint"), cx)),
                )
                .child(field(
                    t(cx, "runtime.launch.preview"),
                    select!(preview, "runtime.launch.preview", PreviewMethodDto,
                        Auto => "runtime.launch.automatic", Latent2Rgb => "runtime.launch.latent",
                        Taesd => "runtime.launch.taesd", None => "common.none"),
                )),
        );
        let check = |key: &'static str, checked, change: fn(&mut Self, bool)| {
            let page = cx.weak_entity();
            Checkbox::new(key)
                .label(t(cx, key))
                .disabled(self.saving)
                .checked(checked)
                .on_change(move |v, _, _, cx| {
                    let _ = page.update(cx, |this, cx| {
                        change(this, v);
                        cx.notify()
                    });
                })
        };
        body = body
            .child(check("runtime.launch.manager", o.enable_manager, |s, v| {
                if let Some(Ok(o)) = &mut s.draft {
                    o.enable_manager = v
                }
            }))
            .child(check(
                "runtime.launch.lan",
                o.listen_lan,
                Self::set_listen_lan,
            ));
        if o.listen_lan {
            let mut warning = column(8.).child(t(cx, "runtime.launch.exposureHint"));
            if !self.lan {
                warning = warning.child(check(
                    "runtime.launch.riskAck",
                    !self.blocked(o, cx),
                    |s, v| s.ack = Some(v),
                ))
            }
            body = body.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(t(cx, "runtime.launch.exposure"))
                    .child(warning),
            );
        }
        let extra = field(
            t(cx, "runtime.launch.extra"),
            Textarea::new(&self.args)
                .disabled(self.saving)
                .aria_label(t(cx, "runtime.launch.extra"))
                // Three rows of 16px.
                .h(px(66.))
                .py_1()
                .rounded(crate::shared::theme::RADIUS_LG)
                .bg(cx.palette().card)
                .font_family(MONO_FONT)
                .text_xs()
                .line_height(px(16.)),
        )
        .child(hint(t(cx, "runtime.launch.extraHint"), cx));
        card.child(
            body.child(extra).child(
                row().child(
                    Button::new("save")
                        .label(t(cx, "runtime.launch.save"))
                        .disabled(self.saving || self.blocked(o, cx))
                        .on_click(cx.listener(|this, _, w, cx| this.save_launch(w, cx))),
                ),
            ),
        )
    }
}
#[test]
fn launch_input_preserves_argument_boundaries() {
    assert_eq!(args(" a b \r\n \n--x"), [" a b ", "--x"]);
    assert_eq!(port(" 65535 "), Some(65535));
    for v in ["+1", "0", "65536", "1e3"] {
        assert_eq!(port(v), None)
    }
}
