//! `preview-dialog.tsx`: one file, with arrows to the neighbouring files of the folder.
//!
//! Audio, video and 3D files play in the viewer window: a native webview cannot be drawn
//! under GPUI overlays (ADR-0003).

use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, FocusHandle, Image, KeyDownEvent, ObjectFit, SharedString, Subscription,
    WeakEntity, Window, div, img, px,
};
use presentation::ipc::gallery_dto::{GalleryEntryDto, GalleryEntryKindDto, GalleryMediaKindDto};

use super::{
    GalleryPage, actions, format,
    thumbnails::{self, Thumb},
};
use crate::shared::{
    i18n::{t, tf},
    theme::{PaletteExt as _, RADIUS_LG},
    ui::{Button, ButtonSize, Lucide, dialogs, sized_icon, tooltip},
};

/// The largest picture read for the dialog.
const PREVIEW_LIMIT: u64 = 256 * 1024 * 1024;

pub struct Preview {
    page: WeakEntity<GalleryPage>,
    pub(super) entry: GalleryEntryDto,
    image: Option<Thumb>,
    /// Whether the picture was read for this dialog rather than borrowed from a tile.
    owned: bool,
    viewer: Option<u64>,
    generation: u64,
    closed: bool,
    pub(super) focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

/// The place of an entry among the files of the folder, and the files beside it.
struct Neighbours {
    position: Option<(usize, usize)>,
    previous: Option<GalleryEntryDto>,
    next: Option<GalleryEntryDto>,
}

/// Opens the dialog. `thumb` is the tile's picture, when it has one.
pub(super) fn open(
    entry: GalleryEntryDto,
    thumb: Option<Thumb>,
    window: &mut Window,
    cx: &mut Context<GalleryPage>,
) -> Entity<Preview> {
    let page = cx.entity();
    let preview = cx.new(|cx| Preview::new(page, entry, thumb, window, cx));
    let state = preview.clone();
    dialogs::open(window, cx, move |dialog, _, cx| {
        let name = SharedString::from(state.read(cx).entry.name.clone());
        dialog
            .w(px(896.))
            .title(
                div()
                    .id("gallery-preview-title")
                    .w_full()
                    .truncate()
                    // Clear of the close button.
                    .pr_8()
                    .line_height(px(24.))
                    .tooltip(tooltip(name.clone()))
                    .child(name),
            )
            .on_ok(|_, _, _| false)
            .child(state.clone())
    });
    let focus = preview.read(cx).focus.clone();
    window.focus(&focus, cx);
    preview
}

impl Preview {
    fn new(
        page: Entity<GalleryPage>,
        entry: GalleryEntryDto,
        thumb: Option<Thumb>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // A refetched listing: follow the entry, or close when it is gone.
        let listing = cx.observe_in(&page, window, |this, page, window, cx| {
            let Some(current) = page.read(cx).data.as_ref().map(|data| {
                data.entries
                    .iter()
                    .find(|entry| {
                        entry.kind == GalleryEntryKindDto::File
                            && entry.location == this.entry.location
                    })
                    .cloned()
            }) else {
                return;
            };
            match current {
                Some(entry) if entry.revision != this.entry.revision => {
                    this.show(entry, None, window, cx)
                }
                Some(_) => cx.notify(),
                None if !this.closed => {
                    this.closed = true;
                    gpui_kit::component::WindowExt::close_dialog(window, cx);
                }
                None => {}
            }
        });
        let release = cx.on_release_in(window, |this, window, cx| {
            this.release_image(window, cx);
            this.close_viewer(cx);
        });
        let mut preview = Self {
            page: page.downgrade(),
            entry: entry.clone(),
            image: None,
            owned: false,
            viewer: None,
            generation: 0,
            closed: false,
            focus: cx.focus_handle(),
            _subscriptions: [listing, release],
        };
        preview.show(entry, thumb, window, cx);
        preview
    }

    fn release_image(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(Thumb::Ready(image)) = self.image.take()
            && self.owned
        {
            thumbnails::release(&image, window, cx);
        }
        self.owned = false;
    }

    fn close_viewer(&mut self, cx: &mut App) {
        if let Some(viewer) = self.viewer.take() {
            crate::viewer::close_if(viewer, cx);
        }
    }

    fn show(
        &mut self,
        entry: GalleryEntryDto,
        thumb: Option<Thumb>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.release_image(window, cx);
        self.close_viewer(cx);
        self.generation += 1;
        self.entry = entry;
        match self.entry.media {
            GalleryMediaKindDto::Image => match thumb {
                Some(ready @ Thumb::Ready(_)) => self.image = Some(ready),
                _ => self.load(cx),
            },
            GalleryMediaKindDto::Video
            | GalleryMediaKindDto::Audio
            | GalleryMediaKindDto::Model3d => {
                self.viewer = Some(crate::viewer::open(&self.entry, cx))
            }
            GalleryMediaKindDto::Other => {}
        }
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.image = Some(Thumb::Loading);
        let generation = self.generation;
        let task = thumbnails::read_image(&self.entry, PREVIEW_LIMIT, cx);
        cx.spawn(async move |this, cx| {
            let image: Result<Arc<Image>, _> = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation == generation {
                    this.owned = true;
                    this.image = Some(image.map_or(Thumb::Failed, Thumb::Ready));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn neighbours(&self, cx: &App) -> Neighbours {
        let page = self.page.upgrade();
        let files: Vec<&GalleryEntryDto> = page
            .as_ref()
            .and_then(|page| page.read(cx).data.as_ref())
            .map(|data| {
                data.entries
                    .iter()
                    .filter(|entry| entry.kind == GalleryEntryKindDto::File)
                    .collect()
            })
            .unwrap_or_default();
        let index = files
            .iter()
            .position(|file| file.location == self.entry.location);
        Neighbours {
            position: index.map(|index| (index + 1, files.len())),
            previous: index
                .and_then(|index| index.checked_sub(1))
                .map(|index| files[index].clone()),
            next: index
                .and_then(|index| files.get(index + 1))
                .map(|entry| (*entry).clone()),
        }
    }

    fn step(&mut self, entry: GalleryEntryDto, window: &mut Window, cx: &mut Context<Self>) {
        let thumb = self
            .page
            .upgrade()
            .and_then(|page| page.read(cx).thumbs.get(&entry).cloned());
        self.show(entry, thumb, window, cx);
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let neighbours = self.neighbours(cx);
        let target = match event.keystroke.key.as_str() {
            "left" => neighbours.previous,
            "right" => neighbours.next,
            _ => return,
        };
        if let Some(entry) = target {
            cx.stop_propagation();
            self.step(entry, window, cx);
        }
    }

    fn content(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let muted = cx.palette().muted_foreground;
        let message = move |text: SharedString| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .text_color(muted)
                .child(sized_icon(Lucide::FileQuestion, px(40.)).text_color(muted))
                .child(div().line_height(px(20.)).child(text))
        };
        let icon = match self.entry.media {
            GalleryMediaKindDto::Other => {
                return message(t(cx, "gallery.preview.none")).into_any_element();
            }
            GalleryMediaKindDto::Image => {
                let failed = t(cx, "gallery.preview.failed");
                return match &self.image {
                    Some(Thumb::Ready(image)) => img(image.clone())
                        .max_w_full()
                        .max_h_full()
                        .object_fit(ObjectFit::Contain)
                        .with_fallback(move || message(failed.clone()).into_any_element())
                        .id("gallery-preview-image")
                        .into_any_element(),
                    Some(Thumb::Failed) => message(failed).into_any_element(),
                    _ => div().into_any_element(),
                };
            }
            GalleryMediaKindDto::Video => Lucide::Film,
            GalleryMediaKindDto::Audio => Lucide::FileAudio,
            GalleryMediaKindDto::Model3d => Lucide::Box,
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .child(sized_icon(icon, px(40.)).text_color(muted))
            .child(
                Button::new("gallery-preview-play")
                    .outline()
                    .size(ButtonSize::IconLg)
                    .icon(Lucide::Play)
                    .accessibility_label(self.entry.name.clone())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_viewer(cx);
                        this.viewer = Some(crate::viewer::open(&this.entry, cx));
                    })),
            )
            .into_any_element()
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let neighbours = self.neighbours(cx);
        let mut description = format::bytes(self.entry.size_bytes);
        if let Some((index, total)) = neighbours.position {
            let position = tf(
                cx,
                "gallery.preview.position",
                &[("index", index.into()), ("total", total.into())],
            );
            description = format!("{description} · {position}");
        }
        let content = self.content(cx);
        let step = |id: &'static str, target: Option<GalleryEntryDto>, cx: &mut Context<Self>| {
            Button::new(id)
                .outline()
                .disabled(target.is_none())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(entry) = &target {
                        this.step(entry.clone(), window, cx);
                    }
                }))
        };
        let previous = step("gallery-preview-previous", neighbours.previous, cx)
            .icon(Lucide::ChevronLeft)
            .label(t(cx, "common.previous"));
        let next = step("gallery-preview-next", neighbours.next, cx)
            .label(t(cx, "common.next"))
            .icon_end(Lucide::ChevronRight);
        let location = self.entry.location.clone();
        div()
            .flex()
            .flex_col()
            .gap_6()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(
                div()
                    .line_height(px(20.))
                    .text_color(p.muted_foreground)
                    .child(description),
            )
            .child(
                div()
                    .flex()
                    .w_full()
                    .h(window.viewport_size().height * 0.6)
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .rounded(RADIUS_LG)
                    .bg(p.muted.opacity(0.4))
                    .child(content),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .gap_2()
                    .child(div().flex().gap_2().child(previous).child(next))
                    .child(
                        Button::new("gallery-preview-reveal")
                            .outline()
                            .icon(Lucide::FolderOpen)
                            .label(t(cx, "common.showInExplorer"))
                            .on_click(move |_, window, cx| {
                                actions::reveal(location.clone(), window, cx)
                            }),
                    ),
            )
    }
}
