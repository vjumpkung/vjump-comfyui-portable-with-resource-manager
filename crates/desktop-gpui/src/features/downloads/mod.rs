//! `downloads-page.tsx`: the persistent queue with the add, import and export dialogs.

mod add_dialog;
mod category_fields;
mod choice_dialog;
mod enqueue;
mod export_dialog;
mod format;
mod import_dialog;
mod queue_table;
mod status_chip;

use std::collections::{BTreeSet, HashMap};

use gpui_kit::component::dialog::DialogId;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, Entity, FocusHandle, SharedString, UniformListScrollHandle, Window, div, px,
    relative,
};

use self::{
    add_dialog::AddDownload,
    enqueue::Enqueue,
    export_dialog::ExportDialog,
    format::{active, sorted},
    import_dialog::ImportPack,
};
use crate::shared::{
    callbacks::Callback,
    i18n::{t, tf},
    stores::{DownloadsStore, SettingsStore},
    theme::PaletteExt as _,
    ui::*,
};

#[derive(Clone)]
pub struct DownloadsPageProps {
    pub on_open_settings: Callback,
}

pub struct DownloadsPage {
    props: DownloadsPageProps,
    store: Entity<DownloadsStore>,
    settings: Entity<SettingsStore>,
    enqueue: Entity<Enqueue>,
    /// Jobs with a pause, resume, retry or cancel under way.
    pending: BTreeSet<String>,
    /// Each row is a tab stop.
    focus: HashMap<String, FocusHandle>,
    scroll: UniformListScrollHandle,
}

/// What a dialog's frame needs to know about the view inside it.
trait DialogBody: Render + Sized {
    fn title(&self, cx: &App) -> SharedString;

    /// While true, Escape, the overlay and the close button do nothing.
    fn locked(&self) -> bool {
        false
    }

    fn opened(&mut self, id: DialogId);

    /// Runs once the dialog is open, which takes focus for itself first.
    fn focus_first(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    /// Escape, the overlay or the close button; `false` keeps the dialog open.
    fn dismiss(&mut self, _: &mut Context<Self>) -> bool {
        true
    }
}

fn open_dialog<V: DialogBody>(view: &Entity<V>, width: f32, window: &mut Window, cx: &mut App) {
    let body = view.clone();
    let id = dialogs::open(window, cx, move |dialog, _, cx| {
        let view = body.read(cx);
        let (title, locked) = (view.title(cx), view.locked());
        let handle = body.clone();
        dialog
            .title(title)
            .w(px(width))
            .close_button(!locked)
            .keyboard(!locked)
            .overlay_closable(!locked)
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| {
                handle.update(cx, |view, cx| !view.locked() && view.dismiss(cx))
            })
            .child(body.clone())
    });
    view.update(cx, |view, cx| {
        view.opened(id);
        view.focus_first(window, cx);
    });
}

/// The description under a dialog's title, then the content at the design's spacing.
fn dialog_body(cx: &App, description: SharedString) -> Div {
    div().flex().flex_col().gap_6().line_height(px(20.)).child(
        div()
            .text_color(cx.palette().muted_foreground)
            .child(description),
    )
}

fn dialog_footer() -> Div {
    div().flex().flex_wrap().justify_end().gap_2()
}

impl DownloadsPage {
    pub fn new(props: DownloadsPageProps, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let on_open_settings = props.on_open_settings.clone();
        let enqueue = cx.new(|_| Enqueue::new(on_open_settings));
        Self {
            props,
            store: DownloadsStore::acquire(cx),
            settings: SettingsStore::acquire(cx),
            enqueue,
            pending: BTreeSet::new(),
            focus: HashMap::new(),
            scroll: UniformListScrollHandle::new(),
        }
    }

    fn open_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| {
            AddDownload::new(
                self.settings.clone(),
                self.enqueue.clone(),
                self.props.on_open_settings.clone(),
                window,
                cx,
            )
        });
        open_dialog(&view, 672., window, cx);
    }

    fn open_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| ImportPack::new(self.enqueue.clone(), window, cx));
        open_dialog(&view, 768., window, cx);
    }

    fn open_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| ExportDialog::new(window, cx));
        open_dialog(&view, 672., window, cx);
    }

    fn header(&self, total: usize, running: usize, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .min_w_0()
                    .child(div().type_page_title().child(t(cx, "nav.downloads")))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(relative(1.65))
                            .text_color(cx.palette().muted_foreground)
                            .child(tf(
                                cx,
                                "downloads.counts",
                                &[("total", total.into()), ("active", running.into())],
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("downloads-import")
                            .outline()
                            .icon(Lucide::FileUp)
                            .label(t(cx, "downloads.import"))
                            .on_click(cx.listener(|p, _, w, cx| p.open_import(w, cx))),
                    )
                    .child(
                        Button::new("downloads-export")
                            .outline()
                            .icon(Lucide::FileDown)
                            .label(t(cx, "downloads.export"))
                            .on_click(cx.listener(|p, _, w, cx| p.open_export(w, cx))),
                    )
                    .child(
                        Button::new("downloads-add")
                            .icon(Lucide::Plus)
                            .label(t(cx, "downloads.add"))
                            .on_click(cx.listener(|p, _, w, cx| p.open_add(w, cx))),
                    ),
            )
    }
}

impl Render for DownloadsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let connected = store.connected();
        let jobs = sorted(store.jobs());
        let total = jobs.len();
        let running = jobs.iter().filter(|job| active(job.state)).count();
        let ids: Vec<String> = jobs.iter().map(|job| job.id.clone()).collect();

        let mut page = div()
            .flex()
            .flex_col()
            .gap_6()
            .child(self.header(total, running, cx));
        if !connected {
            page = page.child(
                div()
                    .text_sm()
                    .text_color(cx.palette().muted_foreground)
                    .child(t(cx, "downloads.connecting")),
            );
        }
        if ids.is_empty() {
            return page.child(
                EmptyState::new(t(cx, "downloads.emptyTitle"))
                    .icon(Lucide::Download)
                    .description(t(cx, "downloads.emptyHint")),
            );
        }
        page.child(self.queue_table(ids.into(), window, cx))
    }
}

#[cfg(test)]
mod tests {
    use presentation::ipc::download_dto::*;

    use super::{
        add_dialog::{build_items, item},
        choice_dialog::choice_target,
        format::{active, percent, size},
        import_dialog::queueable,
    };

    #[test]
    fn paused_counts_as_active() {
        use DownloadStateDto::*;
        assert!(active(Paused));
        assert!(!active(Cancelled));
        assert!(!active(Failed));
        assert!(!active(Completed))
    }
    #[test]
    fn overwrite_requires_observed_identity() {
        assert_eq!(choice_target(true, &None), None);
        let observed = Some(FileIdentityDto {
            size: 1.,
            modified_ns: "1".into(),
            platform_id: "x".into(),
            digest: None,
        });
        assert_eq!(
            choice_target(true, &observed),
            Some(ConflictChoiceDto::Overwrite { approved: observed })
        );
        assert_eq!(
            choice_target(false, &None),
            Some(ConflictChoiceDto::KeepBoth)
        )
    }
    #[test]
    fn enqueue_starts_without_consent() {
        let i = item(1., 2, "vae".into());
        assert!(!i.force);
        assert!(i.conflict.is_none());
        assert_eq!(i.file_index, 2)
    }
    #[test]
    fn binary_bytes() {
        assert_eq!(size(1024.), "1.0 KiB");
        assert_eq!(size(-1.), "0 B")
    }

    #[test]
    fn one_item_per_selected_file_and_a_name_only_for_a_single_one() {
        let two = build_items(7., &[2, 0].into(), " loras ", " sdxl ", "renamed");
        assert_eq!(two.iter().map(|i| i.file_index).collect::<Vec<_>>(), [0, 2]);
        assert!(two.iter().all(|i| i.category == "loras"
            && i.subdirectory == "sdxl"
            && i.filename.is_none()
            && !i.force));
        let one = build_items(7., &[1].into(), "vae", "", " renamed ");
        assert_eq!(one[0].filename.as_deref(), Some("renamed"));
    }

    #[test]
    fn a_pack_queues_only_rows_that_are_selected_and_resolved() {
        let row = |name: &str, resolved: bool| PackPreviewRowDto {
            name: name.into(),
            category: "vae".into(),
            resolution: resolved.then(|| ResolutionDto {
                id: 1.,
                selection_required: false,
                files: vec![ResolvedFileDto {
                    index: 0,
                    provider: ProviderDto::Direct,
                    label: name.into(),
                    filename: name.into(),
                    size: SizeDto {
                        kind: SizeKindDto::Exact,
                        bytes: Some(1.),
                    },
                    sha256: None,
                    suggested_category: None,
                    primary: false,
                }],
            }),
            error: None,
        };
        let rows = [row("a", true), row("b", false), row("c", true)];
        let picked = queueable(&rows, &[2].into(), &Default::default());
        assert_eq!(picked.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0]);
    }

    #[test]
    fn progress_is_empty_without_a_total() {
        let total = |bytes| SizeDto {
            kind: SizeKindDto::Exact,
            bytes,
        };
        assert_eq!(percent(5., &total(None)), 0.);
        assert_eq!(percent(5., &total(Some(10.))), 50.);
        assert_eq!(percent(50., &total(Some(10.))), 100.);
    }
}
