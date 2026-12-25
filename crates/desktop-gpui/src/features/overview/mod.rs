use crate::shared::{
    backend::Backend,
    format,
    i18n::t,
    theme::{MONO_FONT, PaletteExt as _},
    ui::{Badge, BadgeVariant, Card, TypeRoles, error_message, tag_text},
};
use gpui_kit::{Context, Window, div, prelude::*, px};
use presentation::{
    commands::app,
    ipc::{
        dto::{AppInfoDto, CredentialBackendDto},
        error::IpcError,
    },
};

#[derive(Clone, Default)]
pub struct OverviewPageProps {}

pub struct OverviewPage {
    info: Option<Result<AppInfoDto, IpcError>>,
}

fn credentials(kind: &CredentialBackendDto) -> &'static str {
    match kind {
        CredentialBackendDto::Keyring => "overview.keyring",
        CredentialBackendDto::SessionMemory => "overview.session",
    }
}

impl OverviewPage {
    pub fn new(_: OverviewPageProps, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let request = Backend::call(cx, |s| async move { app::app_info(&s).await });
        cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |this, cx| {
                this.info = Some(result);
                cx.notify()
            });
        })
        .detach();
        Self { info: None }
    }
}
impl Render for OverviewPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.palette().muted_foreground;
        let row = |key| {
            div().flex().gap_4().child(
                div()
                    .w(px(160.))
                    .flex_shrink_0()
                    .type_label()
                    .text_color(muted)
                    .child(t(cx, key)),
            )
        };
        // Two pixels down sets the 12px text on the label's baseline.
        let mono = |text: &str| {
            div()
                .flex_1()
                .min_w_0()
                .pt(px(2.))
                .font_family(MONO_FONT)
                .text_xs()
                .line_height(px(16.))
                .child(format::wrap_anywhere(text))
        };
        let body = div().flex().flex_col().gap_3();
        let body = match &self.info {
            None => body.text_color(muted).child(t(cx, "common.loading")),
            Some(Err(e)) => body
                .text_color(cx.palette().destructive_ink)
                .child(error_message(cx, e)),
            Some(Ok(i)) => body
                .child(row("common.version").child(mono(&i.version)))
                .child(row("overview.dataDirectory").child(mono(&i.data_dir)))
                .child(
                    row("overview.credentials").child(
                        Badge::new(tag_text(&t(cx, credentials(&i.credential_backend))))
                            .variant(BadgeVariant::Muted)
                            .type_tag(),
                    ),
                ),
        };
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().type_page_title().child(t(cx, "overview.title")))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(25.))
                            .text_color(muted)
                            .child(t(cx, "overview.description")),
                    ),
            )
            .child(Card::new().title(t(cx, "overview.application")).child(body))
    }
}
#[test]
fn session_credentials_are_distinguished_from_keyring() {
    assert_eq!(
        credentials(&CredentialBackendDto::SessionMemory),
        "overview.session"
    );
    assert_eq!(
        credentials(&CredentialBackendDto::Keyring),
        "overview.keyring"
    );
}
