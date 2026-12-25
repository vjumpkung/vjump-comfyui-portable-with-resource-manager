//! `install-dialog.tsx`: chooses what to prepare. Preparation only produces a review;
//! nothing is installed here.

use gpui_kit::{
    App, Context, Entity, SharedString, WeakEntity, Window,
    component::dialog::{DialogDescription, DialogFooter},
    div,
    prelude::*,
};
use presentation::ipc::node_dto::RegistryNodeDto;

use super::model::is_https_url;
use super::{actions::Preparation, page::CustomNodesPage};
use crate::shared::{
    i18n::{t, tf},
    theme::{MONO_FONT, PaletteExt as _},
    ui::{Alert, Button, InputEvent, InputState, Radio, RadioGroup, TextInput, label},
};

pub(super) struct InstallDialog {
    page: WeakEntity<CustomNodesPage>,
    /// `None` installs from a Git repository.
    pub node: Option<Box<RegistryNodeDto>>,
    git: bool,
    version: Entity<InputState>,
    repository: Entity<InputState>,
    reference: Entity<InputState>,
    touched: bool,
}

impl InstallDialog {
    pub fn new(
        page: WeakEntity<CustomNodesPage>,
        node: Option<Box<RegistryNodeDto>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let latest: SharedString = node
            .as_ref()
            .and_then(|n| n.latest_version.clone())
            .map(Into::into)
            .unwrap_or_else(|| t(cx, "setup.latestRelease"));
        let branch = t(cx, "customNodes.install.defaultBranch");
        let url = node
            .as_ref()
            .and_then(|n| n.repository.clone())
            .unwrap_or_default();
        let version = cx.new(|cx| InputState::new(window, cx).placeholder(latest));
        let repository = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://github.com/owner/repository")
                .default_value(url)
        });
        let reference = cx.new(|cx| InputState::new(window, cx).placeholder(branch));
        for input in [&version, &repository, &reference] {
            cx.subscribe(input, |dialog, _, event: &InputEvent, cx| match event {
                InputEvent::PressEnter { .. } => dialog.submit(cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            })
            .detach();
        }
        Self {
            page,
            git: node.is_none(),
            node,
            version,
            repository,
            reference,
            touched: false,
        }
    }

    fn url_error(&self, cx: &App) -> bool {
        self.git && !is_https_url(self.repository.read(cx).value().trim())
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        self.touched = true;
        cx.notify();
        if self.url_error(cx) {
            return;
        }
        let value = |input: &Entity<InputState>, cx: &App| {
            let text = input.read(cx).value().trim().to_string();
            (!text.is_empty()).then_some(text)
        };
        let preparation = match (&self.node, self.git) {
            (Some(node), false) => Preparation::Registry {
                id: node.id.clone(),
                version: value(&self.version, cx),
            },
            _ => Preparation::Git {
                repository: self.repository.read(cx).value().trim().to_string(),
                reference: value(&self.reference, cx),
            },
        };
        let _ = self.page.update(cx, |page, cx| {
            page.install_dialog = None;
            page.prepare(preparation, cx);
            cx.notify();
        });
    }

    fn set_git(&mut self, git: bool, cx: &mut Context<Self>) {
        self.git = git;
        cx.notify();
    }
}

/// The dialog's title.
pub(super) fn title(node: Option<&RegistryNodeDto>, cx: &App) -> SharedString {
    match node {
        Some(node) => tf(
            cx,
            "customNodes.installName",
            &[("name", (&node.name).into())],
        ),
        None => t(cx, "customNodes.install.gitTitle"),
    }
}

impl Render for InstallDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let field = |name: SharedString| div().flex().flex_col().gap_1p5().child(label(name));
        let hint = |text: SharedString| div().text_xs().text_color(p.muted_foreground).child(text);
        let input = |state: &Entity<InputState>, name: SharedString| {
            TextInput::new(state)
                .accessibility_label(name)
                .font_family(MONO_FONT)
        };

        let mut body = div()
            .flex()
            .flex_col()
            .gap_6()
            .text_sm()
            .child(DialogDescription::new().child(t(cx, "customNodes.install.hint")));

        if let Some(node) = &self.node
            && (node.flagged || node.deprecated)
        {
            let key = if node.flagged && node.deprecated {
                "customNodes.install.flaggedDeprecated"
            } else if node.flagged {
                "customNodes.install.flagged"
            } else {
                "customNodes.install.deprecated"
            };
            body = body.child(Alert::new().description(t(cx, key)));
        }

        let mut form = div().flex().flex_col().gap_4();
        if self.node.as_ref().is_some_and(|n| n.repository.is_some()) {
            let dialog = cx.weak_entity();
            let choice = |id: &'static str, git: bool, key| {
                let dialog = dialog.clone();
                Radio::new(id)
                    .label(t(cx, key))
                    .checked(self.git == git)
                    .on_select(move |_, cx| {
                        let _ = dialog.update(cx, |dialog, cx| dialog.set_git(git, cx));
                    })
            };
            form = form.child(
                RadioGroup::new("install-source")
                    .child(choice(
                        "install-source-registry",
                        false,
                        "customNodes.install.registryRelease",
                    ))
                    .child(choice(
                        "install-source-git",
                        true,
                        "customNodes.install.gitRepository",
                    )),
            );
        }
        if self.git {
            let repository = t(cx, "customNodes.install.repositoryUrl");
            let reference = t(cx, "customNodes.install.reference");
            let invalid = self.touched && self.url_error(cx);
            form = form
                .child(
                    field(repository.clone())
                        .child(input(&self.repository, repository).invalid(invalid))
                        .when(invalid, |field| {
                            field.child(
                                div()
                                    .text_xs()
                                    .text_color(p.destructive_ink)
                                    .child(t(cx, "customNodes.install.repositoryError")),
                            )
                        }),
                )
                .child(field(reference.clone()).child(input(&self.reference, reference)));
        } else {
            let version = t(cx, "customNodes.install.version");
            form = form.child(
                field(version.clone())
                    .child(input(&self.version, version))
                    .child(hint(t(cx, "customNodes.install.latestHint"))),
            );
        }
        form = form.child(
            DialogFooter::new()
                .child(
                    Button::new("install-cancel")
                        .outline()
                        .label(t(cx, "common.cancel"))
                        .on_click(cx.listener(|dialog, _, _, cx| {
                            let _ = dialog.page.update(cx, |page, cx| {
                                page.install_dialog = None;
                                cx.notify();
                            });
                        })),
                )
                .child(
                    Button::new("install-prepare")
                        .label(t(cx, "customNodes.install.prepare"))
                        .on_click(cx.listener(|dialog, _, _, cx| dialog.submit(cx))),
                ),
        );
        body.child(form)
    }
}
