//! `credentials-panel.tsx`: the download tokens, which live in the OS keyring.
use super::*;
use crate::shared::local_time::date_time;

pub(super) struct Credential {
    kind: CredentialKindDto,
    label: &'static str,
    input: Entity<InputState>,
    status: Option<CredentialStatusDto>,
    saving: bool,
    testing: bool,
    clearing: bool,
}
impl Credential {
    pub(super) fn new(
        index: usize,
        kind: CredentialKindDto,
        label: &'static str,
        w: &mut Window,
        cx: &mut Context<SettingsPage>,
    ) -> Self {
        Self {
            kind,
            label,
            input: token_input(index, w, cx),
            status: None,
            saving: false,
            testing: false,
            clearing: false,
        }
    }
    fn is_set(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.is_set)
    }
}
/// A masked field that submits on Enter.
fn token_input(index: usize, w: &mut Window, cx: &mut Context<SettingsPage>) -> Entity<InputState> {
    let input = cx.new(|cx| InputState::new(w, cx).masked(true));
    cx.subscribe_in(&input, w, move |s, _, event: &InputEvent, w, cx| {
        if matches!(event, InputEvent::PressEnter { .. }) {
            s.set_token(index, w, cx)
        }
    })
    .detach();
    input
}
fn test_label(result: TestResult) -> (&'static str, &'static str) {
    match result {
        TestResult::Valid => (
            "settings.credentials.valid",
            "settings.credentials.acceptedToast",
        ),
        TestResult::Invalid => (
            "settings.credentials.invalid",
            "settings.credentials.invalidToast",
        ),
        TestResult::Absent => (
            "settings.credentials.absent",
            "settings.credentials.absentToast",
        ),
        TestResult::BackendUnavailable => (
            "settings.credentials.unavailable",
            "settings.credentials.unavailableToast",
        ),
        TestResult::BackendLocked => (
            "settings.credentials.locked",
            "settings.credentials.lockedToast",
        ),
        TestResult::NetworkFailure => (
            "settings.credentials.network",
            "settings.credentials.networkToast",
        ),
    }
}
impl SettingsPage {
    /// The placeholders say whether a save replaces a token, in the current language.
    pub(super) fn relabel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        for c in &self.credentials {
            let text = t(
                cx,
                if c.is_set() {
                    "settings.credentials.replace"
                } else {
                    "settings.credentials.paste"
                },
            );
            c.input
                .update(cx, |input, cx| input.set_placeholder(text, w, cx));
        }
    }
    pub(super) fn refresh_token(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let kind = self.credentials[i].kind;
        let task = Backend::call(cx, move |s| async move {
            settings::secret_status(&s, kind).await
        });
        self.watch(task, w, cx, move |s, result, w, cx| {
            if let Ok(status) = result {
                s.credentials[i].status = Some(status);
                s.relabel(w, cx)
            }
        });
    }
    fn set_token(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let c = &mut self.credentials[i];
        if c.saving {
            return;
        }
        let kind = c.kind;
        let provider = c.label;
        let value = c.input.read(cx).value().trim().to_owned();
        // The secret leaves with the old field, its undo history included.
        c.input = token_input(i, w, cx);
        c.saving = !value.is_empty();
        self.relabel(w, cx);
        cx.notify();
        if value.is_empty() {
            return;
        }
        let task = Backend::call(cx, move |s| async move {
            settings::secret_set(&s, SecretSetInput { kind, value }).await
        });
        self.watch(task, w, cx, move |s, result, w, cx| {
            s.credentials[i].saving = false;
            match result {
                Ok(_) => {
                    let message = tf(
                        cx,
                        "settings.credentials.savedToast",
                        &[("provider", provider.into())],
                    );
                    toast::success(w, cx, message)
                }
                Err(e) => Self::toast_error(&e, w, cx),
            }
            s.refresh_token(i, w, cx)
        });
    }
    fn test_token(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let c = &mut self.credentials[i];
        if c.testing || !c.is_set() {
            return;
        }
        c.testing = true;
        let kind = c.kind;
        let provider = c.label;
        let task = Backend::call(cx, move |s| async move {
            downloads::secret_test(&s, kind).await
        });
        self.watch(task, w, cx, move |s, result, w, cx| {
            s.credentials[i].testing = false;
            match result {
                Ok(r) if r.result == TestResult::Valid => {
                    let message = tf(
                        cx,
                        "settings.credentials.acceptedToast",
                        &[("provider", provider.into())],
                    );
                    toast::success(w, cx, message)
                }
                Ok(r) => {
                    let message = t(cx, test_label(r.result).1);
                    toast::error(w, cx, message)
                }
                Err(e) => Self::toast_error(&e, w, cx),
            }
            s.refresh_token(i, w, cx)
        });
    }
    fn clear_token(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let c = &mut self.credentials[i];
        if c.clearing || !c.is_set() {
            return;
        }
        c.clearing = true;
        let kind = c.kind;
        let provider = c.label;
        let task = Backend::call(cx, move |s| async move {
            settings::secret_clear(&s, kind).await
        });
        self.watch(task, w, cx, move |s, result, w, cx| {
            s.credentials[i].clearing = false;
            match result {
                Ok(_) => {
                    let message = tf(
                        cx,
                        "settings.credentials.clearedToast",
                        &[("provider", provider.into())],
                    );
                    toast::success(w, cx, message)
                }
                Err(e) => Self::toast_error(&e, w, cx),
            }
            s.refresh_token(i, w, cx)
        });
    }
    fn credential(&self, i: usize, cx: &Context<Self>) -> Div {
        let c = &self.credentials[i];
        let set = c.is_set();
        let label = tf(
            cx,
            "settings.credentials.tokenLabel",
            &[("provider", c.label.into())],
        );
        let badge = match &c.status {
            Some(_) if set => t(cx, "settings.credentials.set"),
            Some(_) => t(cx, "settings.credentials.notSet"),
            None => "...".into(),
        };
        let header = row()
            .child(
                div()
                    .text_color(cx.palette().muted_foreground)
                    .child(icon(Lucide::KeyRound)),
            )
            .child(div().font_weight(FontWeight::SEMIBOLD).child(label.clone()))
            .child(
                Badge::new(tag_text(&badge))
                    .variant(if set {
                        BadgeVariant::Default
                    } else {
                        BadgeVariant::Muted
                    })
                    .type_tag(),
            )
            .children(c.status.as_ref().map(|status| {
                hint(
                    t(
                        cx,
                        if status.backend == CredentialBackendDto::Keyring {
                            "settings.credentials.keyring"
                        } else {
                            "settings.credentials.session"
                        },
                    ),
                    cx,
                )
            }));
        let form = row()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(px(448.))
                    .child(TextInput::new(&c.input).accessibility_label(label)),
            )
            .child(
                Button::new(("set-token", i))
                    .label(t(cx, "settings.credentials.setAction"))
                    .disabled(c.saving)
                    .on_click(cx.listener(move |s, _, w, cx| s.set_token(i, w, cx))),
            )
            .child(
                Button::new(("test-token", i))
                    .outline()
                    .label(t(
                        cx,
                        if c.testing {
                            "settings.credentials.testing"
                        } else {
                            "settings.credentials.test"
                        },
                    ))
                    .disabled(!set || c.testing)
                    .on_click(cx.listener(move |s, _, w, cx| s.test_token(i, w, cx))),
            )
            .child(
                Button::new(("clear-token", i))
                    .outline()
                    .label(t(cx, "settings.credentials.clear"))
                    .disabled(!set || c.clearing)
                    .on_click(cx.listener(move |s, _, w, cx| s.clear_token(i, w, cx))),
            );
        let tested = c
            .status
            .as_ref()
            .and_then(|s| s.last_test.as_ref())
            .map(|test| {
                hint(
                    tf(
                        cx,
                        "settings.credentials.tested",
                        &[
                            ("result", t(cx, test_label(test.result).0).into()),
                            (
                                "when",
                                date_time(test.tested_at * 1000.)
                                    .map_or_else(|| t(cx, "common.unknownValue"), Into::into)
                                    .into(),
                            ),
                        ],
                    ),
                    cx,
                )
            });
        column(12.).child(header).child(form).children(tested)
    }
    pub(super) fn tokens(&self, cx: &Context<Self>) -> Card {
        let mut body = column(20.);
        if self
            .credentials
            .iter()
            .any(|c| c.status.as_ref().is_some_and(|s| s.session_only_warning))
        {
            body = body.child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .rounded(crate::shared::theme::RADIUS_XL)
                    .bg(cx.palette().note_bg)
                    .px_5()
                    .py_4()
                    .child(div().mt_0p5().child(icon(Lucide::ShieldAlert)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(t(cx, "settings.credentials.sessionHint")),
                    ),
            )
        }
        for i in 0..self.credentials.len() {
            if i > 0 {
                body = body.child(separator(cx))
            }
            body = body.child(self.credential(i, cx))
        }
        Card::new()
            .title(t(cx, "settings.credentials.title"))
            .description(t(cx, "settings.credentials.hint"))
            .child(body)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locked_and_invalid_are_distinct() {
        assert_ne!(
            test_label(TestResult::BackendLocked),
            test_label(TestResult::Invalid)
        );
        assert_eq!(
            test_label(TestResult::NetworkFailure).1,
            "settings.credentials.networkToast"
        )
    }
}
