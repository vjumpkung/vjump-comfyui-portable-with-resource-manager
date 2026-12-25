//! `transfer-dialog.tsx`: moves or copies the entries into the folder being browsed. Only
//! folders are listed; the destination is always the browsed folder itself.

use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, BoxShadow, ClickEvent, Context, Entity, KeyboardButton, Role, SharedString, WeakEntity,
    Window, div, px,
};
use presentation::{
    commands::gallery::{gallery_copy, gallery_list, gallery_move},
    ipc::gallery_dto::{
        GalleryEntryDto, GalleryEntryKindDto, GalleryEntryRefDto, GalleryListingDto,
        GalleryLocationDto, GalleryTransferInput,
    },
};

use super::{
    GalleryPage,
    actions::{self, Batch},
    format, nav,
};
use crate::shared::{
    backend::Backend,
    i18n::t,
    theme::{PaletteExt as _, RADIUS_MD},
    ui::{Button, Lucide, ScrollY as _, dialogs, sized_icon, spinner},
};

pub struct Transfer {
    page: WeakEntity<GalleryPage>,
    moving: bool,
    items: Vec<GalleryEntryRefDto>,
    pub(super) dir: GalleryLocationDto,
    listing: Option<GalleryListingDto>,
    listing_error: Option<SharedString>,
    failure: Option<SharedString>,
    pending: bool,
    generation: u64,
}

/// Opens the dialog in the folder the entries are listed in.
pub(super) fn open(
    entries: &[GalleryEntryDto],
    moving: bool,
    dir: GalleryLocationDto,
    listing: Option<GalleryListingDto>,
    window: &mut Window,
    cx: &mut Context<GalleryPage>,
) -> Entity<Transfer> {
    let page = cx.weak_entity();
    let items = format::entry_refs(entries);
    let title = actions::count(
        cx,
        if moving {
            "gallery.move.title"
        } else {
            "gallery.copy.title"
        },
        items.len(),
    );
    let transfer = cx.new(|cx| {
        let mut transfer = Transfer {
            page,
            moving,
            items,
            dir,
            listing,
            listing_error: None,
            failure: None,
            pending: false,
            generation: 0,
        };
        transfer.fetch(cx);
        transfer
    });
    let state = transfer.clone();
    dialogs::open(window, cx, move |dialog, _, _| {
        let cancel = state.clone();
        dialog
            .w(px(512.))
            .title(title.clone())
            .on_cancel(move |_, _, cx| !cancel.read(cx).pending)
            .on_ok(|_, _, _| false)
            .child(state.clone())
    });
    transfer
}

impl Transfer {
    fn fetch(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let dir = self.dir.clone();
        let task = Backend::call(
            cx,
            move |state| async move { gallery_list(&state, dir).await },
        );
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                match result {
                    Ok(listing) => {
                        this.listing = Some(listing);
                        this.listing_error = None;
                    }
                    Err(error) => this.listing_error = Some(actions::message(cx, &error)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn browse(&mut self, dir: GalleryLocationDto, cx: &mut Context<Self>) {
        if dir == self.dir {
            return;
        }
        self.dir = dir;
        self.listing = None;
        self.listing_error = None;
        self.fetch(cx);
        cx.notify();
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.listing.is_none() {
            return;
        }
        self.pending = true;
        self.failure = None;
        cx.notify();
        let input = GalleryTransferInput {
            items: self.items.clone(),
            destination: self.dir.clone(),
        };
        let moving = self.moving;
        let task = Backend::call(cx, move |state| async move {
            if moving {
                gallery_move(&state, input).await
            } else {
                gallery_copy(&state, input).await
            }
        });
        let this = cx.weak_entity();
        actions::mutate(
            task,
            self.page.clone(),
            window,
            cx,
            move |result, window, cx| match result {
                Ok(report) => {
                    window.close_dialog(cx);
                    let action = if moving { Batch::Move } else { Batch::Copy };
                    actions::report(&report, action, window, cx);
                }
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.pending = false;
                        this.failure =
                            (!actions::is_busy(&error)).then(|| actions::message(cx, &error));
                        cx.notify();
                    });
                }
            },
        );
    }

    fn folder(&self, folder: &GalleryEntryDto, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = *cx.palette();
        let ring = vec![
            BoxShadow::new(px(0.), px(0.), p.ring)
                .spread_radius(px(2.))
                .inset(),
        ];
        let target = folder.location.clone();
        BaseButton::new(SharedString::from(format!(
            "gallery-folder-{}",
            format::key_of(&folder.location)
        )))
        .accessibility_label(folder.name.clone())
        .flex()
        .flex_shrink_0()
        .w_full()
        .items_center()
        .justify_start()
        .gap_2()
        .px_2()
        .py_1p5()
        .rounded(RADIUS_MD)
        .text_sm()
        .line_height(px(20.))
        .hover(move |style| style.bg(p.muted))
        .focus_visible(move |style| style.shadow(ring))
        .child(sized_icon(Lucide::Folder, px(16.)).text_color(p.muted_foreground))
        .child(div().min_w_0().truncate().child(folder.name.clone()))
        // Only a double click or Enter enters: one click must not change the destination.
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            let enter = match event {
                ClickEvent::Keyboard(press) => press.button == KeyboardButton::Enter,
                _ => event.click_count() == 2,
            };
            if enter {
                this.browse(target.clone(), cx);
            }
        }))
    }

    fn folders(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = *cx.palette();
        let row = |text: SharedString| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .p_2()
                .line_height(px(20.))
                .text_color(p.muted_foreground)
                .child(text)
        };
        let mut list = div()
            .id("gallery-transfer-folders")
            .role(Role::List)
            .aria_label(t(cx, "gallery.transfer.folders"))
            .flex()
            .flex_col()
            .gap_1()
            .min_h(px(96.))
            .max_h(px(224.))
            .rounded(RADIUS_MD)
            .border_1()
            .border_color(p.border)
            .p_1();
        match (&self.listing, &self.listing_error) {
            (Some(listing), _) => {
                let folders: Vec<_> = listing
                    .entries
                    .iter()
                    .filter(|entry| entry.kind == GalleryEntryKindDto::Directory)
                    .collect();
                if folders.is_empty() {
                    list = list.child(row(t(cx, "gallery.transfer.noFolders")));
                }
                for folder in folders {
                    list = list.child(self.folder(folder, cx));
                }
            }
            (None, Some(error)) => {
                list = list.child(row(error.clone()).text_color(p.destructive_ink))
            }
            (None, None) => {
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .p_2()
                        .line_height(px(20.))
                        .text_color(p.muted_foreground)
                        .child(spinner())
                        .child(t(cx, "gallery.loading")),
                )
            }
        }
        list.scroll_y()
    }
}

impl Render for Transfer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let area_view = cx.weak_entity();
        let crumb_view = cx.weak_entity();
        let area = self.dir.area;
        let toggle = nav::area_toggle(
            "gallery-transfer-area",
            area,
            move |area, _, cx: &mut App| {
                let path = String::new();
                let _ = area_view.update(cx, |this, cx| {
                    this.browse(GalleryLocationDto { area, path }, cx)
                });
            },
            cx,
        );
        let crumbs = nav::breadcrumb(
            "gallery-transfer-crumb",
            &self.dir,
            move |path, _, cx: &mut App| {
                let _ = crumb_view.update(cx, |this, cx| {
                    this.browse(GalleryLocationDto { area, path }, cx)
                });
            },
            cx,
        );
        let folders = self.folders(cx);
        let confirm = if self.moving {
            t(cx, "gallery.move.confirm")
        } else {
            t(cx, "gallery.copy.confirm")
        };
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .line_height(px(20.))
                    .text_color(p.muted_foreground)
                    .child(t(cx, "gallery.transfer.hint")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(toggle)
                    .child(crumbs)
                    .child(folders)
                    .when_some(self.failure.clone(), |this, failure| {
                        this.child(
                            div()
                                .line_height(px(20.))
                                .text_color(p.destructive_ink)
                                .child(failure),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("gallery-transfer-cancel")
                            .outline()
                            .disabled(self.pending)
                            .label(t(cx, "common.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("gallery-transfer-confirm")
                            .loading(self.pending)
                            .disabled(self.listing.is_none() || self.pending)
                            .label(confirm)
                            .on_click(cx.listener(|this, _, window, cx| this.confirm(window, cx))),
                    ),
            )
    }
}
