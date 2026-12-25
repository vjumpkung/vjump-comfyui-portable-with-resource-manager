//! `settings-form.tsx`: the stored preferences.
use super::*;

pub(super) struct Draft {
    /// The stored settings the form was built from.
    base: SettingsDto,
    pub(super) value: SettingsDto,
    /// Download concurrency, registry cache lifetime and bandwidth cap.
    pub(super) inputs: [Entity<InputState>; 3],
    pub(super) invalid: [bool; 3],
}
fn positive(s: &str) -> Option<u32> {
    let s = s.trim();
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|v| *v > 0)
}
impl SettingsPage {
    pub(super) fn sync(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.relabel(w, cx);
        let store = self.store.read(cx);
        // A save shows in the store before it is confirmed; keep what was typed until then.
        if store.saving() {
            return;
        }
        if let Some(value) = store.data().cloned() {
            self.adopt(value, w, cx)
        }
    }
    /// Starts the form over from the stored settings, unless they are the ones it shows.
    pub(super) fn adopt(&mut self, value: SettingsDto, w: &mut Window, cx: &mut Context<Self>) {
        if self.draft.as_ref().is_some_and(|d| d.base == value) {
            return;
        }
        let inputs = [
            value.download_concurrency.to_string(),
            value.registry_cache_ttl.to_string(),
            value
                .bandwidth_cap_kib_s
                .map(|n| n.to_string())
                .unwrap_or_default(),
        ]
        .map(|v| {
            let input = cx.new(|cx| InputState::new(w, cx).default_value(v));
            cx.subscribe_in(&input, w, |s, _, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    s.save(w, cx)
                }
            })
            .detach();
            input
        });
        let unlimited = t(cx, "common.unlimited");
        inputs[2].update(cx, |input, cx| input.set_placeholder(unlimited, w, cx));
        self.draft = Some(Draft {
            base: value.clone(),
            value,
            inputs,
            invalid: [false; 3],
        });
        cx.notify()
    }
    fn save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.store.read(cx).saving() {
            return;
        }
        let Some(d) = &mut self.draft else { return };
        let [a, b, c] = d.inputs.each_ref().map(|v| v.read(cx).value().to_string());
        let (n, ttl, cap) = (positive(&a), positive(&b), positive(&c));
        d.invalid = [
            n.is_none(),
            ttl.is_none(),
            !c.trim().is_empty() && cap.is_none(),
        ];
        cx.notify();
        if d.invalid.contains(&true) {
            return;
        }
        let mut next = d.value.clone();
        next.download_concurrency = n.unwrap();
        next.registry_cache_ttl = ttl.unwrap();
        next.bandwidth_cap_kib_s = cap;
        let task = self.store.update(cx, |s, cx| s.update(next, cx));
        self.watch(task, w, cx, |_, r, w, cx| match r {
            Ok(_) => {
                let message = t(cx, "settings.saved");
                toast::success(w, cx, message)
            }
            Err(e) => Self::toast_error(&e, w, cx),
        });
    }
    fn choice<T: Copy + PartialEq + 'static>(
        &self,
        key: &'static str,
        value: T,
        options: Vec<(T, SharedString)>,
        set: fn(&mut SettingsDto, T),
        cx: &Context<Self>,
    ) -> Div {
        let page = cx.weak_entity();
        let current = options
            .iter()
            .position(|o| o.0 == value)
            .unwrap_or_default();
        let select = OptionsSelect::new(key)
            .w_full()
            .accessibility_label(t(cx, key))
            .value(current.to_string())
            .options(
                options
                    .iter()
                    .enumerate()
                    .map(|(i, (_, label))| SelectOption::new(i.to_string(), label.clone())),
            )
            .on_change(move |v, _, cx| {
                if let Some((v, _)) = v.parse::<usize>().ok().and_then(|i| options.get(i)) {
                    let _ = page.update(cx, |s, cx| {
                        if let Some(d) = &mut s.draft {
                            set(&mut d.value, *v);
                            cx.notify()
                        }
                    });
                }
            });
        column(6.).child(label(t(cx, key))).child(select)
    }
    pub(super) fn preferences(&self, cx: &Context<Self>) -> Card {
        let card = Card::new()
            .title(t(cx, "settings.preferences"))
            .description(t(cx, "settings.storageHint"));
        let Some(d) = &self.draft else {
            return card.child(match self.store.read(cx).error() {
                Some(e) => div()
                    .text_color(cx.palette().destructive_ink)
                    .child(error_message(cx, e)),
                None => muted(t(cx, "settings.loading"), cx),
            });
        };
        let number = |i: usize, key, error| {
            let mut field = column(6.).child(label(t(cx, key))).child(
                TextInput::new(&d.inputs[i])
                    .invalid(d.invalid[i])
                    .accessibility_label(t(cx, key)),
            );
            if d.invalid[i] {
                field = field.child(hint(t(cx, error), cx).text_color(cx.palette().destructive_ink))
            }
            field
        };
        let v = &d.value;
        let fields = div()
            .grid()
            .grid_cols(2)
            .gap_5()
            .child(number(
                0,
                "settings.concurrency",
                "settings.validation.concurrency",
            ))
            .child(self.choice(
                "settings.hfEngine",
                v.hf_engine,
                vec![
                    (HfEngineDto::HfCli, t(cx, "settings.engine.hfCli")),
                    (HfEngineDto::Native, t(cx, "settings.engine.native")),
                ],
                |v, x| v.hf_engine = x,
                cx,
            ))
            .child(self.choice(
                "settings.closeBehavior",
                v.close_behavior,
                vec![
                    (CloseBehaviorDto::Ask, t(cx, "settings.close.ask")),
                    (CloseBehaviorDto::StopComfy, t(cx, "settings.close.stop")),
                    (
                        CloseBehaviorDto::KeepRunningHeadless,
                        t(cx, "settings.close.background"),
                    ),
                ],
                |v, x| v.close_behavior = x,
                cx,
            ))
            .child(self.choice(
                "settings.theme",
                v.theme,
                vec![
                    (ThemeDto::System, t(cx, "settings.theme.system")),
                    (ThemeDto::Light, t(cx, "settings.theme.light")),
                    (ThemeDto::Dark, t(cx, "settings.theme.dark")),
                ],
                |v, x| v.theme = x,
                cx,
            ))
            .child(
                self.choice(
                    "settings.language",
                    v.language,
                    LANGUAGES
                        .map(|(lang, name)| {
                            (
                                if lang.code() == "en" {
                                    LanguageDto::En
                                } else {
                                    LanguageDto::Th
                                },
                                name.into(),
                            )
                        })
                        .to_vec(),
                    |v, x| v.language = x,
                    cx,
                ),
            )
            .child(number(1, "settings.registryTtl", "settings.validation.ttl"))
            .child(
                number(2, "settings.bandwidth", "settings.validation.bandwidth")
                    .child(hint(t(cx, "settings.bandwidthHint"), cx)),
            );
        let page = cx.weak_entity();
        let danger = FieldSet::new()
            .legend(t(cx, "settings.dangerZone"))
            .child(
                Checkbox::new("skip-security")
                    .label(t(cx, "settings.skipSecurityConfirmations"))
                    .checked(v.skip_security_confirmations)
                    .on_change(move |on, _, _, cx| {
                        let _ = page.update(cx, |s, cx| {
                            if let Some(d) = &mut s.draft {
                                d.value.skip_security_confirmations = on;
                                cx.notify()
                            }
                        });
                    }),
            )
            .child(
                Alert::destructive()
                    .title(t(cx, "settings.skipSecurityConfirmations"))
                    .description(t(cx, "settings.skipSecurityWarning")),
            );
        card.child(
            column(20.).child(fields).child(danger).child(
                row().child(
                    Button::new("save-settings")
                        .disabled(self.store.read(cx).saving())
                        .label(t(cx, "settings.save"))
                        .on_click(cx.listener(|s, _, w, cx| s.save(w, cx))),
                ),
            ),
        )
    }
}
#[test]
fn positive_decimal_only() {
    for s in ["", "0", "+1", "-1", "2.1", "1e3", "4294967296", "1 2"] {
        assert_eq!(positive(s), None)
    }
    assert_eq!(positive(" 004 "), Some(4));
    assert_eq!(positive("4294967295"), Some(u32::MAX))
}
