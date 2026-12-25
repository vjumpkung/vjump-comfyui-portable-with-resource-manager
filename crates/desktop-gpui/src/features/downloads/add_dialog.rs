//! `add-download-dialog.tsx`: URL or repository in, one job per selected file out.

use std::collections::BTreeSet;

use gpui_kit::component::{WindowExt as _, dialog::DialogId, input::Input};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, Entity, Focusable as _, FontWeight, SharedString, Window, div, px,
};
use presentation::{
    commands::downloads::dl_resolve,
    ipc::{download_dto::*, error::IpcError},
};

use super::{
    DialogBody, dialog_body, dialog_footer,
    enqueue::{Enqueue, Then},
    format::{CATEGORIES, file_size, guess_provider, needs_token, total_size},
};
use crate::shared::{
    backend::Backend,
    callbacks::Callback,
    i18n::{t, tf},
    stores::SettingsStore,
    theme::{PaletteExt as _, RADIUS_LG, focus_ring},
    ui::*,
};

pub(super) fn item(id: f64, index: u32, category: String) -> EnqueueItemInput {
    EnqueueItemInput {
        resolution_id: id,
        file_index: index,
        category,
        subdirectory: String::new(),
        filename: None,
        force: false,
        conflict: None,
    }
}

/// One item per selected file, in file order; a chosen name applies to a single file only.
pub(super) fn build_items(
    id: f64,
    selected: &BTreeSet<u32>,
    category: &str,
    subdirectory: &str,
    filename: &str,
) -> Vec<EnqueueItemInput> {
    let filename = Some(filename.trim()).filter(|name| !name.is_empty() && selected.len() == 1);
    selected
        .iter()
        .map(|index| {
            let mut item = item(id, *index, category.trim().into());
            item.subdirectory = subdirectory.trim().into();
            item.filename = filename.map(str::to_owned);
            item
        })
        .collect()
}

fn initial(files: &[ResolvedFileDto]) -> BTreeSet<u32> {
    files
        .iter()
        .filter(|f| f.primary || files.len() == 1)
        .map(|f| f.index)
        .collect()
}

fn field(hint: SharedString, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(hint))
}

pub(super) struct AddDownload {
    settings: Entity<SettingsStore>,
    enqueue: Entity<Enqueue>,
    on_open_settings: Callback,
    url: Entity<InputState>,
    pub(super) custom: Entity<InputState>,
    pub(super) subfolder: Entity<InputState>,
    filename: Entity<InputState>,
    filter: Entity<InputState>,
    /// A deliberate choice; until then the security setting decides.
    consent: Option<bool>,
    resolution: Option<ResolutionDto>,
    selected: BTreeSet<u32>,
    pub(super) category: String,
    error: Option<IpcError>,
    looking: bool,
    /// Tells a current lookup from one the address has moved on from.
    lookup: u64,
    submitting: bool,
    dialog: Option<DialogId>,
}

impl AddDownload {
    pub(super) fn new(
        settings: Entity<SettingsStore>,
        enqueue: Entity<Enqueue>,
        on_open_settings: Callback,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let url = field("https://civitai.com/models/...".into(), window, cx);
        let custom = field(t(cx, "downloads.folderName"), window, cx);
        let subfolder = field(t(cx, "downloads.subfolderExample"), window, cx);
        let filename = field(SharedString::default(), window, cx);
        let filter = field(t(cx, "common.filter"), window, cx);
        cx.subscribe_in(
            &url,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.resolution = None;
                    this.error = None;
                    this.looking = false;
                    this.lookup += 1;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.look_up(window, cx),
                _ => {}
            },
        )
        .detach();
        cx.subscribe(&custom, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.category = input.read(cx).value().to_string();
                cx.notify();
            }
        })
        .detach();
        for input in [&subfolder, &filename, &filter] {
            cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
        }
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self {
            settings,
            enqueue,
            on_open_settings,
            url,
            custom,
            subfolder,
            filename,
            filter,
            consent: None,
            resolution: None,
            selected: BTreeSet::new(),
            category: String::new(),
            error: None,
            looking: false,
            lookup: 0,
            submitting: false,
            dialog: None,
        }
    }

    fn address(&self, cx: &App) -> String {
        self.url.read(cx).value().trim().to_string()
    }

    fn consent(&self, cx: &App) -> bool {
        self.consent.unwrap_or_else(|| {
            self.settings
                .read(cx)
                .data()
                .is_some_and(|s| s.skip_security_confirmations)
        })
    }

    fn can_look_up(&self, cx: &App) -> bool {
        let address = self.address(cx);
        let plain = address.to_lowercase().starts_with("http://");
        !self.looking && !address.is_empty() && !(plain && !self.consent(cx))
    }

    fn look_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_look_up(cx) {
            return;
        }
        let input = ResolveInput {
            url: self.address(cx),
            http_confirmed: self.consent(cx),
        };
        self.looking = true;
        self.error = None;
        self.lookup += 1;
        let lookup = self.lookup;
        cx.notify();
        let task = Backend::call(cx, move |s| async move { dl_resolve(&s, input).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                if this.lookup != lookup {
                    return;
                }
                this.looking = false;
                match result {
                    Ok(resolution) => this.resolved(resolution, window, cx),
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn resolved(&mut self, resolution: ResolutionDto, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = initial(&resolution.files);
        self.category = resolution
            .files
            .iter()
            .find(|f| self.selected.contains(&f.index))
            .and_then(|f| f.suggested_category.clone())
            .unwrap_or_default();
        let custom = if CATEGORIES.contains(&self.category.as_str()) {
            String::new()
        } else {
            self.category.clone()
        };
        self.custom
            .update(cx, |input, cx| input.set_value(custom, window, cx));
        self.filename
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.resolution = Some(resolution);
        self.name_hint(window, cx);
    }

    fn selected_file(&self) -> Option<&ResolvedFileDto> {
        self.resolution
            .as_ref()?
            .files
            .iter()
            .find(|f| self.selected.contains(&f.index))
    }

    /// The optional file name shows the provider's own name as its placeholder.
    fn name_hint(&self, window: &mut Window, cx: &mut Context<Self>) {
        let hint = self
            .selected_file()
            .map(|f| f.filename.clone())
            .unwrap_or_default();
        self.filename
            .update(cx, |input, cx| input.set_placeholder(hint, window, cx));
    }

    fn toggle(&mut self, index: u32, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on {
            self.selected.insert(index);
        } else {
            self.selected.remove(&index);
        }
        self.name_hint(window, cx);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(resolution) = &self.resolution else {
            return;
        };
        if self.submitting || self.selected.is_empty() || self.category.trim().is_empty() {
            return;
        }
        let items = build_items(
            resolution.id,
            &self.selected,
            &self.category,
            &self.subfolder.read(cx).value(),
            &self.filename.read(cx).value(),
        );
        self.submitting = true;
        cx.notify();
        Enqueue::submit(&self.enqueue, items, Then::Close(self.dialog), window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn link_form(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = *cx.palette();
        let address = self.address(cx);
        let plain = address.to_lowercase().starts_with("http://");
        let focused = self.url.read(cx).focus_handle(cx).is_focused(window);
        let input = Input::new(&self.url)
            .h_10()
            .px_3()
            .rounded(RADIUS_LG)
            .bg(p.card)
            .text_sm()
            .aria_label(t(cx, "downloads.link"))
            .prefix(
                div()
                    .mr(px(2.))
                    .text_color(p.muted_foreground)
                    .child(icon(Lucide::Link2)),
            );
        let weak = cx.weak_entity();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(label(t(cx, "downloads.link")))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .child(input)
                            .when(focused, |this| {
                                this.child(focus_ring(RADIUS_LG, px(0.), cx))
                            }),
                    )
                    .child(
                        Button::new("add-look-up")
                            .label(t(cx, "downloads.lookUp"))
                            .loading(self.looking)
                            .disabled(!self.can_look_up(cx))
                            .on_click(cx.listener(|this, _, w, cx| this.look_up(w, cx))),
                    ),
            )
            .children(guess_provider(cx, &address).map(|provider| {
                div().flex().child(
                    Badge::new(tag_text(&provider))
                        .variant(BadgeVariant::Outline)
                        .type_tag(),
                )
            }))
            .when(plain, |this| {
                this.child(
                    Checkbox::new("add-http-consent")
                        .label(t(cx, "downloads.httpConsent"))
                        .checked(self.consent(cx))
                        .on_change(move |on, _, _, cx| {
                            weak.update(cx, |this, cx| {
                                this.consent = Some(on);
                                cx.notify();
                            })
                            .ok();
                        }),
                )
            })
    }

    fn file_list(&self, files: &[ResolvedFileDto], cx: &mut Context<Self>) -> Div {
        let p = *cx.palette();
        let needle = self.filter.read(cx).value().to_lowercase();
        let shown: Vec<_> = files
            .iter()
            .filter(|f| {
                format!("{} {}", f.filename, f.label)
                    .to_lowercase()
                    .contains(&needle)
            })
            .collect();
        let count = shown.len();
        let rows = shown.into_iter().enumerate().map(|(row, f)| {
            let index = f.index;
            let on = self.selected.contains(&index);
            let name: SharedString = if f.primary {
                tf(
                    cx,
                    "downloads.primaryFile",
                    &[("filename", (&f.filename).into())],
                )
            } else {
                f.filename.clone().into()
            };
            let weak = cx.weak_entity();
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .when(row + 1 < count, |this| {
                    this.border_b_1().border_color(p.border)
                })
                .child(
                    Checkbox::new(SharedString::from(format!("add-file-{index}")))
                        .checked(on)
                        .accessibility_label(name.clone())
                        .on_change(move |on, _, window, cx| {
                            weak.update(cx, |this, cx| this.toggle(index, on, window, cx))
                                .ok();
                        }),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("add-file-text-{index}")))
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.toggle(index, !on, window, cx)
                        }))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                        .child(
                            div()
                                .text_xs()
                                .line_height(px(16.))
                                .text_color(p.muted_foreground)
                                .child(file_size(cx, &f.size)),
                        ),
                )
        });
        let rows: Vec<_> = rows.collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(tf(
                        cx,
                        "downloads.filesSelected",
                        &[
                            ("count", self.selected.len().into()),
                            ("total", files.len().into()),
                        ],
                    )))
                    .when(files.len() > 8, |this| {
                        this.child(
                            TextInput::new(&self.filter)
                                .accessibility_label(t(cx, "downloads.filterFiles"))
                                .max_w(px(192.)),
                        )
                    }),
            )
            .child(
                div()
                    .id("add-files")
                    .flex()
                    .flex_col()
                    .max_h(px(240.))
                    .rounded(RADIUS_LG)
                    .border_1()
                    .border_color(p.border)
                    .children(rows)
                    .scroll_y(),
            )
    }

    fn resolved_block(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = *cx.palette();
        let resolution = self.resolution.as_ref()?;
        let files = &resolution.files;
        let mut block = div().flex().flex_col().gap_4();
        if files.len() > 1 {
            block = block.child(self.file_list(files, cx));
        } else if let Some(f) = files.first() {
            let checksum = if f.sha256.is_some() {
                "downloads.checksumPublished"
            } else {
                "status.unverified"
            };
            block = block.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap_x_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(f.filename.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.muted_foreground)
                            .child(format!("{} · {}", file_size(cx, &f.size), t(cx, checksum))),
                    ),
            );
        }
        let suggested = self
            .selected_file()
            .and_then(|f| f.suggested_category.clone());
        block = block.child(self.category_fields(suggested, cx));
        if self.selected.len() == 1 {
            block = block.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(label(t(cx, "downloads.optionalFilename")))
                    .child(
                        TextInput::new(&self.filename)
                            .accessibility_label(t(cx, "downloads.optionalFilename")),
                    ),
            );
        }
        Some(block)
    }
}

impl DialogBody for AddDownload {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "downloads.add")
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }

    fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.url.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Render for AddDownload {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body =
            dialog_body(cx, t(cx, "downloads.linkHint")).child(self.link_form(window, cx));
        if let Some(error) = &self.error {
            let mut alert = Alert::destructive().description(error_message(cx, error));
            if needs_token(&error.code) {
                alert = alert.child(
                    div().mt_3().flex().child(
                        Button::new("add-open-settings")
                            .outline()
                            .sm()
                            .label(t(cx, "common.openSettings"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.close(window, cx);
                                (this.on_open_settings)(window, cx);
                            })),
                    ),
                );
            }
            body = body.child(alert);
        }
        body = body.children(self.resolved_block(cx));

        let ready = self.resolution.is_some()
            && !self.selected.is_empty()
            && !self.category.trim().is_empty();
        let download = if self.selected.len() > 1 {
            let bytes: f64 = self
                .resolution
                .iter()
                .flat_map(|r| &r.files)
                .filter(|f| self.selected.contains(&f.index))
                .filter_map(|f| f.size.bytes)
                .sum();
            tf(
                cx,
                "downloads.downloadFiles",
                &[
                    ("count", self.selected.len().into()),
                    ("size", total_size(cx, bytes).into()),
                ],
            )
        } else {
            t(cx, "common.download")
        };
        body.child(
            dialog_footer()
                .child(
                    Button::new("add-cancel")
                        .outline()
                        .label(t(cx, "common.cancel"))
                        .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                )
                .child(
                    Button::new("add-download")
                        .label(download)
                        .disabled(!ready || self.submitting)
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                ),
        )
    }
}
