//! `import-pack-dialog.tsx`: preview a resource list or pack index, deselect, then queue.

use std::collections::{BTreeSet, HashMap};

use gpui_kit::component::{WindowExt as _, dialog::DialogId};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, FontWeight, SharedString, Window, div, px};
use presentation::{commands::downloads::dl_import_pack, ipc::download_dto::*};

use super::{
    DialogBody,
    add_dialog::item,
    dialog_body, dialog_footer,
    enqueue::{Enqueue, Then},
    format::{file_size, total_size},
};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    theme::{MONO_FONT, PaletteExt as _, RADIUS_LG},
    ui::*,
};

/// The file a row would queue: the chosen one, else the primary, else the first.
fn row_file(row: &PackPreviewRowDto, choice: Option<u32>) -> Option<&ResolvedFileDto> {
    let files = &row.resolution.as_ref()?.files;
    match choice {
        Some(index) => files.iter().find(|f| f.index == index),
        None => files.iter().find(|f| f.primary).or_else(|| files.first()),
    }
}

pub(super) fn queueable<'a>(
    rows: &'a [PackPreviewRowDto],
    deselected: &BTreeSet<usize>,
    choices: &HashMap<usize, u32>,
) -> Vec<(usize, &'a ResolvedFileDto)> {
    rows.iter()
        .enumerate()
        .filter(|(index, _)| !deselected.contains(index))
        .filter_map(|(index, row)| Some((index, row_file(row, choices.get(&index).copied())?)))
        .collect()
}

pub(super) struct ImportPack {
    enqueue: Entity<Enqueue>,
    url: Entity<InputState>,
    /// The chosen file's name and text.
    file: Option<(SharedString, String)>,
    rows: Option<Vec<PackPreviewRowDto>>,
    deselected: BTreeSet<usize>,
    choices: HashMap<usize, u32>,
    error: Option<SharedString>,
    previewing: bool,
    submitting: bool,
    dialog: Option<DialogId>,
}

impl ImportPack {
    pub(super) fn new(
        enqueue: Entity<Enqueue>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let url = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://example.com/resource_list.json")
        });
        cx.subscribe(&url, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                if !input.read(cx).value().is_empty() {
                    this.file = None;
                }
                cx.notify();
            }
        })
        .detach();
        Self {
            enqueue,
            url,
            file: None,
            rows: None,
            deselected: BTreeSet::new(),
            choices: HashMap::new(),
            error: None,
            previewing: false,
            submitting: false,
            dialog: None,
        }
    }

    fn pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let dialog = rfd::AsyncFileDialog::new().add_filter("JSON", &["json"]);
            let Some(file) = dialog.pick_file().await else {
                return;
            };
            let path = file.path().to_owned();
            let name: SharedString = file.file_name().into();
            let text = cx
                .background_executor()
                .spawn(async move { std::fs::read_to_string(path) })
                .await;
            this.update_in(cx, |this, window, cx| match text {
                Ok(text) => {
                    this.file = Some((name, text));
                    this.url
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    cx.notify();
                }
                Err(error) => toast::error(window, cx, error.to_string()),
            })
            .ok();
        })
        .detach();
    }

    /// The link wins over the file; `None` while there is neither.
    fn source(&self, cx: &App) -> Option<ImportPackInput> {
        let url = self.url.read(cx).value().trim().to_string();
        if !url.is_empty() {
            return Some(ImportPackInput {
                source: PackSourceDto::Url,
                value: url,
            });
        }
        let (_, text) = self.file.as_ref().filter(|(_, text)| !text.is_empty())?;
        Some(ImportPackInput {
            source: PackSourceDto::Json,
            value: text.clone(),
        })
    }

    fn preview(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.source(cx).filter(|_| !self.previewing) else {
            return;
        };
        self.previewing = true;
        self.error = None;
        cx.notify();
        let task = Backend::call(cx, move |s| async move { dl_import_pack(&s, input).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.previewing = false;
                match result {
                    Ok(rows) => {
                        this.deselected = rows
                            .iter()
                            .enumerate()
                            .filter(|(_, row)| row.resolution.is_none())
                            .map(|(index, _)| index)
                            .collect();
                        this.choices.clear();
                        this.rows = Some(rows);
                    }
                    Err(error) => this.error = Some(error_message(cx, &error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rows) = &self.rows else {
            return;
        };
        let items: Vec<_> = queueable(rows, &self.deselected, &self.choices)
            .into_iter()
            .filter_map(|(index, file)| {
                let row = &rows[index];
                let resolution = row.resolution.as_ref()?;
                Some(item(resolution.id, file.index, row.category.clone()))
            })
            .collect();
        if self.submitting || items.is_empty() {
            return;
        }
        self.submitting = true;
        cx.notify();
        Enqueue::submit(&self.enqueue, items, Then::Close(self.dialog), window, cx);
    }

    fn sources(&self, cx: &mut Context<Self>) -> Div {
        let p = *cx.palette();
        let column = || div().flex().flex_col().flex_1().min_w_0().gap_1p5();
        div()
            .flex()
            .items_start()
            .gap_4()
            .child(
                column().child(label(t(cx, "downloads.fromLink"))).child(
                    TextInput::new(&self.url).accessibility_label(t(cx, "downloads.fromLink")),
                ),
            )
            .child(
                column().child(label(t(cx, "downloads.fromFile"))).child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .h_10()
                        .px_1()
                        .rounded(RADIUS_LG)
                        .border_1()
                        .border_color(p.input)
                        .bg(p.card)
                        .child(
                            Button::new("pack-file")
                                .ghost()
                                .sm()
                                .label(t(cx, "common.browse"))
                                .accessibility_label(t(cx, "downloads.fromFile"))
                                .on_click(cx.listener(|this, _, w, cx| this.pick(w, cx))),
                        )
                        .children(self.file.as_ref().map(|(name, _)| {
                            div().flex_1().min_w_0().truncate().child(name.clone())
                        })),
                ),
            )
    }

    fn contents(&self, rows: &[PackPreviewRowDto], cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let count = rows.len();
        let items: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let file = row_file(row, self.choices.get(&index).copied());
                let name: SharedString = row.name.clone().into();
                let weak = cx.weak_entity();
                let mono = |text: String| div().font_family(MONO_FONT).child(text);
                let mut meta = div()
                    .flex()
                    .flex_wrap()
                    .gap_x_1()
                    .text_xs()
                    .line_height(px(16.))
                    .text_color(p.muted_foreground)
                    .child(mono(row.category.clone()));
                if let Some(file) = file {
                    meta = meta
                        .child("·")
                        .child(mono(file.filename.clone()))
                        .child(format!("· {}", file_size(cx, &file.size)));
                }
                let mut text = div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                    .child(meta)
                    .children(row.error.as_ref().map(|error| {
                        div()
                            .text_xs()
                            .line_height(px(16.))
                            .text_color(p.destructive_ink)
                            .child(error.message.clone())
                    }));
                let files = row.resolution.iter().flat_map(|r| &r.files);
                if files.clone().count() > 1 {
                    let options: Vec<_> = files
                        .map(|candidate| {
                            SelectOption::new(
                                candidate.index.to_string(),
                                format!(
                                    "{} ({})",
                                    candidate.filename,
                                    file_size(cx, &candidate.size)
                                ),
                            )
                        })
                        .collect();
                    let chosen = file.map_or(0, |f| f.index);
                    text = text.child(
                        OptionsSelect::new(SharedString::from(format!("pack-choice-{index}")))
                            .size(SelectSize::Sm)
                            .mt_1()
                            .value(chosen.to_string())
                            .accessibility_label(tf(
                                cx,
                                "downloads.fileFor",
                                &[("name", (&name).into())],
                            ))
                            .options(options)
                            .on_change(cx.listener(move |this, value: &SharedString, _, cx| {
                                if let Ok(value) = value.parse() {
                                    this.choices.insert(index, value);
                                    cx.notify();
                                }
                            })),
                    );
                }
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_start()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .when(index + 1 < count, |this| {
                        this.border_b_1().border_color(p.border)
                    })
                    .child(
                        Checkbox::new(SharedString::from(format!("pack-row-{index}")))
                            .accessibility_label(tf(
                                cx,
                                "downloads.includeFile",
                                &[("name", (&name).into())],
                            ))
                            .disabled(file.is_none())
                            .checked(file.is_some() && !self.deselected.contains(&index))
                            .on_change(move |on, _, _, cx| {
                                weak.update(cx, |this, cx| {
                                    if on {
                                        this.deselected.remove(&index);
                                    } else {
                                        this.deselected.insert(index);
                                    }
                                    cx.notify();
                                })
                                .ok();
                            }),
                    )
                    .child(text)
            })
            .collect();
        div()
            .id("pack-contents")
            .flex()
            .flex_col()
            .max_h(px(320.))
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(p.border)
            .children(items)
            .scroll_y()
    }
}

impl DialogBody for ImportPack {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "downloads.importTitle")
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }

    fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.url.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Render for ImportPack {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = dialog_body(cx, t(cx, "downloads.importHint"))
            .child(self.sources(cx))
            .child(
                div().flex().child(
                    Button::new("pack-preview")
                        .label(t(cx, "downloads.preview"))
                        .loading(self.previewing)
                        .disabled(self.previewing || self.source(cx).is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.preview(cx))),
                ),
            );
        if let Some(error) = &self.error {
            body = body.child(Alert::destructive().description(error.clone()));
        }
        let mut queued = 0;
        let mut bytes = 0.;
        if let Some(rows) = &self.rows {
            for (_, file) in queueable(rows, &self.deselected, &self.choices) {
                queued += 1;
                bytes += file.size.bytes.unwrap_or_default();
            }
            body = body.child(self.contents(rows, cx));
        }
        let queue = if queued > 0 {
            tf(
                cx,
                "downloads.queueCount",
                &[
                    ("count", queued.into()),
                    ("size", total_size(cx, bytes).into()),
                ],
            )
        } else {
            t(cx, "downloads.queue")
        };
        body.child(
            dialog_footer()
                .child(
                    Button::new("pack-cancel")
                        .outline()
                        .label(t(cx, "common.cancel"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(id) = this.dialog.take() {
                                window.close_dialog_by_id(id, cx);
                            }
                        })),
                )
                .child(
                    Button::new("pack-queue")
                        .label(queue)
                        .disabled(queued == 0 || self.submitting)
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                ),
        )
    }
}
