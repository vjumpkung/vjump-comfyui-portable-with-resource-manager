//! `gallery-page.tsx`: ComfyUI's input and output folders as a grid of previews. Entries are
//! named by area and relative path; only the backend opens files.

mod actions;
mod delete;
mod format;
mod grid;
mod nav;
mod preview;
mod rename;
#[cfg(test)]
mod tests;
mod thumbnails;
mod transfer;

use std::collections::HashSet;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Pixels, Role, SharedString, Subscription, UniformListScrollHandle, Window,
    div, px,
};
use presentation::{
    commands::gallery::gallery_list,
    ipc::{
        error::IpcError,
        gallery_dto::{
            GalleryAreaDto, GalleryEntryDto, GalleryEntryKindDto, GalleryListingDto,
            GalleryLocationDto,
        },
    },
};

use crate::shared::{
    backend::Backend,
    i18n::t,
    theme::PaletteExt as _,
    ui::{Button, EmptyState, ErrorNotice, Lucide, TypeRoles as _},
};

#[derive(Clone, Default)]
pub struct GalleryPageProps {}

pub struct GalleryPage {
    dir: GalleryLocationDto,
    /// The last listing of `dir`; kept while it is fetched again.
    data: Option<GalleryListingDto>,
    error: Option<IpcError>,
    fetching: bool,
    /// Numbers the requests, so only the newest answer is taken.
    generation: u64,
    /// Numbers the changes of `data`.
    revision: u64,
    selected: HashSet<String>,
    thumbs: thumbnails::Thumbnails,
    scroll: UniformListScrollHandle,
    /// The measured width of the grid.
    width: Option<Pixels>,
    #[cfg(test)]
    preview: Option<gpui_kit::WeakEntity<preview::Preview>>,
    _release: Subscription,
}

impl GalleryPage {
    pub fn new(_: GalleryPageProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let release = cx.on_release_in(window, |_, _, cx| crate::viewer::close(cx));
        let mut page = Self {
            dir: GalleryLocationDto {
                area: GalleryAreaDto::Input,
                path: String::new(),
            },
            data: None,
            error: None,
            fetching: false,
            generation: 0,
            revision: 0,
            selected: HashSet::new(),
            thumbs: Default::default(),
            scroll: UniformListScrollHandle::new(),
            width: None,
            #[cfg(test)]
            preview: None,
            _release: release,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.fetching = true;
        let generation = self.generation;
        // A retry of a failed listing reads "Loading" again.
        if self.data.is_none() {
            self.error = None;
        }
        let dir = self.dir.clone();
        let task = Backend::call(
            cx,
            move |state| async move { gallery_list(&state, dir).await },
        );
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                if generation != page.generation {
                    return;
                }
                page.fetching = false;
                match result {
                    Ok(listing) => page.show(listing),
                    Err(error) => page.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show(&mut self, listing: GalleryListingDto) {
        self.data = Some(listing);
        self.error = None;
        self.revision += 1;
    }

    /// Stands in for a listing the backend answered.
    #[cfg(test)]
    fn set_listing(&mut self, listing: GalleryListingDto, cx: &mut Context<Self>) {
        self.generation += 1;
        self.fetching = false;
        self.show(listing);
        cx.notify();
    }

    fn navigate(&mut self, dir: GalleryLocationDto, cx: &mut Context<Self>) {
        self.selected.clear();
        if dir != self.dir {
            self.dir = dir;
            self.data = None;
            self.error = None;
            self.revision += 1;
            self.scroll = UniformListScrollHandle::new();
            // The old folder's pictures are no longer wanted.
            self.thumbs.queue.clear();
            self.thumbs.items.clear();
            crate::viewer::close(cx);
            self.load(cx);
        }
        cx.notify();
    }

    fn select(&mut self, key: String, cx: &mut Context<Self>) {
        self.selected = HashSet::from([key]);
        cx.notify();
    }

    fn toggle(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.selected.remove(&key) {
            self.selected.insert(key);
        }
        cx.notify();
    }

    fn entries(&self) -> &[GalleryEntryDto] {
        self.data
            .as_ref()
            .map(|data| data.entries.as_slice())
            .unwrap_or_default()
    }

    /// The selected entries, in listing order.
    fn chosen(&self) -> Vec<GalleryEntryDto> {
        self.entries()
            .iter()
            .filter(|entry| self.selected.contains(&format::key_of(&entry.location)))
            .cloned()
            .collect()
    }

    fn open(&mut self, entry: &GalleryEntryDto, window: &mut Window, cx: &mut Context<Self>) {
        if entry.kind == GalleryEntryKindDto::Directory {
            return self.navigate(entry.location.clone(), cx);
        }
        let thumb = self.thumbs.get(entry).cloned();
        let _preview = preview::open(entry.clone(), thumb, window, cx);
        #[cfg(test)]
        {
            self.preview = Some(_preview.downgrade());
        }
    }

    fn header(&self, chosen: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = *cx.palette();
        let mut count = actions::count(cx, "common.itemCount", self.entries().len()).to_string();
        if chosen > 0 {
            let selected = actions::count(cx, "gallery.selected", chosen);
            count = format!("{count} · {selected}");
        }
        let view = cx.weak_entity();
        let toggle = nav::area_toggle(
            "gallery-area",
            self.dir.area,
            move |area, _, cx| {
                let path = String::new();
                let _ = view.update(cx, |page, cx| {
                    page.navigate(GalleryLocationDto { area, path }, cx)
                });
            },
            cx,
        );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .child(div().type_page_title().child(t(cx, "gallery.title")))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(24.75))
                            .text_color(p.muted_foreground)
                            .child(count),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(toggle)
                    .child(
                        Button::new("gallery-refresh")
                            .outline()
                            .icon(Lucide::RefreshCw)
                            .loading(self.fetching)
                            .disabled(self.fetching)
                            .label(t(cx, "common.refresh"))
                            .on_click(cx.listener(|page, _, _, cx| page.load(cx))),
                    )
                    .child(
                        Button::new("gallery-explorer")
                            .outline()
                            .icon(Lucide::FolderOpen)
                            .disabled(self.error.is_some())
                            .label(t(cx, "gallery.openInExplorer"))
                            .on_click(cx.listener(|page, _, window, cx| {
                                actions::reveal(page.dir.clone(), window, cx)
                            })),
                    ),
            )
    }

    fn toolbar(&self, chosen: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let single = chosen == 1;
        let button = |id: &'static str, icon: Lucide, label: SharedString| {
            Button::new(id).outline().icon(icon).label(label)
        };
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                button("gallery-rename", Lucide::Pencil, t(cx, "common.rename"))
                    .disabled(!single)
                    .on_click(cx.listener(|page, _, window, cx| {
                        if let [entry] = page.chosen().as_slice() {
                            rename::open(entry.clone(), window, cx);
                        }
                    })),
            )
            .child(
                button("gallery-move", Lucide::FolderInput, t(cx, "gallery.moveTo"))
                    .on_click(cx.listener(|page, _, window, cx| page.transfer(true, window, cx))),
            )
            .child(
                button("gallery-copy", Lucide::Copy, t(cx, "gallery.copyTo"))
                    .on_click(cx.listener(|page, _, window, cx| page.transfer(false, window, cx))),
            )
            .child(
                button("gallery-delete", Lucide::Trash2, t(cx, "common.delete")).on_click(
                    cx.listener(|page, _, window, cx| {
                        delete::open(&page.chosen(), window, cx);
                    }),
                ),
            )
            .child(
                button(
                    "gallery-show",
                    Lucide::FolderOpen,
                    t(cx, "common.showInExplorer"),
                )
                .disabled(!single)
                .on_click(cx.listener(|page, _, window, cx| {
                    if let [entry] = page.chosen().as_slice() {
                        actions::reveal(entry.location.clone(), window, cx);
                    }
                })),
            )
    }

    fn transfer(&mut self, moving: bool, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.chosen();
        transfer::open(
            &chosen,
            moving,
            self.dir.clone(),
            self.data.clone(),
            window,
            cx,
        );
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(data) = &self.data {
            if data.entries.is_empty() {
                return EmptyState::new(t(cx, "gallery.empty"))
                    .icon(Lucide::Images)
                    .description(t(cx, "gallery.emptyHint"))
                    .into_any_element();
            }
            return self.grid(window, cx);
        }
        match &self.error {
            Some(error) if error.code == "gallery_not_installed" => {
                EmptyState::new(t(cx, "gallery.notInstalled.title"))
                    .icon(Lucide::Images)
                    .description(t(cx, "gallery.notInstalled.hint"))
                    .into_any_element()
            }
            Some(error) => {
                let view = cx.weak_entity();
                ErrorNotice::new("gallery-error", actions::message(cx, error))
                    .on_retry(move |_, cx| {
                        let _ = view.update(cx, |page, cx| page.load(cx));
                    })
                    .into_any_element()
            }
            None => div()
                .id("gallery-loading")
                .role(Role::Status)
                .text_sm()
                .line_height(px(20.))
                .text_color(cx.palette().muted_foreground)
                .child(t(cx, "gallery.loading"))
                .into_any_element(),
        }
    }
}

impl Render for GalleryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self
            .entries()
            .iter()
            .filter(|entry| self.selected.contains(&format::key_of(&entry.location)))
            .count();
        let view = cx.weak_entity();
        let area = self.dir.area;
        let crumbs = nav::breadcrumb(
            "gallery-crumb",
            &self.dir,
            move |path, _, cx| {
                let _ = view.update(cx, |page, cx| {
                    page.navigate(GalleryLocationDto { area, path }, cx)
                });
            },
            cx,
        );
        let warnings = self.data.as_ref().map_or(0, |data| data.warnings.len());
        let header = self.header(chosen, cx);
        let toolbar = (chosen > 0).then(|| self.toolbar(chosen, cx));
        let body = self.body(window, cx);
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(header)
            .child(crumbs)
            .children(toolbar)
            .child(body)
            .when(warnings > 0, |this| {
                this.child(
                    div()
                        .text_xs()
                        .line_height(px(16.))
                        .text_color(cx.palette().muted_foreground)
                        .child(actions::count(cx, "gallery.warnings", warnings)),
                )
            })
    }
}
