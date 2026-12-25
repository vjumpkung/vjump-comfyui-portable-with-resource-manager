//! `entry-grid.tsx`: tiles windowed by row, so a folder of thousands of files only mounts
//! what is on screen.

use std::ops::Range;

use gpui_kit::base::{ElementExt as _, ScrollBounce, Toggle};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, BoxShadow, ClickEvent, Context, Div, FontWeight, KeyboardButton, ObjectFit, Pixels,
    Role, SharedString, Window, div, img, px, uniform_list,
};
use presentation::ipc::gallery_dto::{GalleryEntryDto, GalleryEntryKindDto, GalleryMediaKindDto};

use super::{GalleryPage, format, thumbnails::Thumb};
use crate::shared::{
    i18n::{t, tf},
    theme::{PaletteExt as _, RADIUS_LG, RADIUS_MD},
    ui::{Checkbox, Lucide, sized_icon, tooltip},
};

/// The narrowest a tile gets; the grid fits as many columns as this allows.
const TILE_WIDTH: f32 = 168.;
/// A row is a tile plus the gap below it.
const ROW_HEIGHT: f32 = 208.;
/// Used until the grid has been measured.
const FALLBACK_COLUMNS: usize = 4;
/// The width the web's scrollbar takes from the grid.
const GUTTER: f32 = 10.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub columns: usize,
    pub rows: usize,
    pub height: f32,
    pub gutter: f32,
}

/// Columns, rows and height of `count` tiles in a grid `width` wide, at most `max` tall.
pub fn layout(count: usize, width: Option<f32>, max: f32) -> Layout {
    let columns = |gutter: f32| {
        width.map_or(FALLBACK_COLUMNS, |width| {
            (((width - gutter) / TILE_WIDTH).floor() as usize).max(1)
        })
    };
    let mut gutter = 0.;
    let mut fit = columns(gutter);
    if count.div_ceil(fit) as f32 * ROW_HEIGHT > max {
        gutter = GUTTER;
        fit = columns(gutter);
    }
    let rows = count.div_ceil(fit);
    Layout {
        columns: fit,
        rows,
        height: (rows as f32 * ROW_HEIGHT).min(max),
        gutter,
    }
}

impl GalleryPage {
    pub(super) fn grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let count = self.data.as_ref().map_or(0, |data| data.entries.len());
        let max = f32::from(window.viewport_size().height) * 0.65;
        let layout = layout(count, self.width.map(f32::from), max);
        let page = cx.weak_entity();
        let list = uniform_list(
            "gallery-rows",
            layout.rows,
            cx.processor(move |page, range: Range<usize>, window, cx| {
                page.rows(range, layout, window, cx)
            }),
        )
        .size_full()
        .track_scroll(&self.scroll);
        div()
            .id("gallery-entries")
            .role(Role::Group)
            .aria_label(t(cx, "gallery.entries"))
            .relative()
            .w_full()
            .h(px(layout.height))
            // Claims the wheel ahead of the scrolling page around the grid.
            .child(ScrollBounce::new("gallery-wheel", &self.scroll, list))
            .when(layout.gutter > 0., |this| {
                this.vertical_scrollbar(&self.scroll)
            })
            .on_prepaint(move |bounds, window, cx| {
                let width: Pixels = bounds.size.width;
                if page
                    .upgrade()
                    .is_some_and(|page| page.read(cx).width != Some(width))
                {
                    let page = page.clone();
                    // A notification during a draw is dropped.
                    window.on_next_frame(move |_, cx| {
                        let _ = page.update(cx, |page, cx| {
                            page.width = Some(width);
                            cx.notify();
                        });
                    });
                }
            })
            .into_any_element()
    }

    fn rows(
        &mut self,
        range: Range<usize>,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let columns = layout.columns;
        // The list lays the first row out alone to measure it; that is not what is visible.
        if range != (0..1) || layout.rows == 1 {
            self.want_thumbnails(
                range.start * columns..range.end * columns,
                columns,
                window,
                cx,
            );
        }
        range
            .map(|row| {
                let mut line = div()
                    .flex()
                    .gap_3()
                    .w_full()
                    .h(px(ROW_HEIGHT))
                    .pb_3()
                    .pr(px(layout.gutter));
                for index in row * columns..(row + 1) * columns {
                    let entry = self
                        .data
                        .as_ref()
                        .and_then(|data| data.entries.get(index))
                        .cloned();
                    line = line.child(match entry {
                        Some(entry) => self.tile(entry, cx),
                        // Keeps the last row's tiles as wide as the others.
                        None => div().flex_1().min_w_0(),
                    });
                }
                line
            })
            .collect()
    }

    fn tile(&self, entry: GalleryEntryDto, cx: &mut Context<Self>) -> Div {
        let p = *cx.palette();
        let key = format::key_of(&entry.location);
        let selected = self.selected.contains(&key);
        let meta: SharedString = match entry.kind {
            GalleryEntryKindDto::File => format::bytes(entry.size_bytes).into(),
            GalleryEntryKindDto::Directory => t(cx, "gallery.folder"),
        };
        let name = SharedString::from(entry.name.clone());
        let picture = self.picture(&entry, cx);
        let check_label = tf(cx, "gallery.select", &[("name", name.clone().into())]);
        let ring = vec![
            BoxShadow::new(px(0.), px(0.), p.ring)
                .spread_radius(px(2.))
                .inset(),
        ];
        let page = cx.weak_entity();
        let toggle = Toggle::new(SharedString::from(format!("gallery-tile-{key}")))
            .pressed(selected)
            .accessibility_label(format!("{name} {meta}"))
            .size_full()
            .flex_col()
            .items_stretch()
            .justify_start()
            .gap_1p5()
            .p_2()
            .rounded(RADIUS_LG)
            .border_1()
            .map(|this| {
                if selected {
                    // An inset shadow starts at the outer edge, so 2px shows 1px inside the border.
                    this.border_color(p.input).bg(p.muted).shadow(vec![
                        BoxShadow::new(px(0.), px(0.), p.input)
                            .spread_radius(px(2.))
                            .inset(),
                    ])
                } else {
                    this.border_color(p.border)
                        .bg(p.card)
                        .hover(move |style| style.bg(p.muted.opacity(0.5)))
                }
            })
            .focus_visible(move |style| style.shadow(ring))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .rounded(RADIUS_MD)
                    .bg(p.muted.opacity(0.5))
                    .child(picture),
            )
            .child(
                div()
                    .id(SharedString::from(format!("gallery-name-{key}")))
                    .w_full()
                    .truncate()
                    .text_sm()
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .tooltip(tooltip(name.clone()))
                    .child(name),
            )
            .child(
                div()
                    .text_xs()
                    .line_height(px(16.))
                    .text_color(p.muted_foreground)
                    .child(meta),
            )
            .on_change(move |_, event, window, cx| {
                let _ = page.update(cx, |page, cx| page.activate(&entry, event, window, cx));
            });
        let page = cx.weak_entity();
        let checkbox = Checkbox::new(SharedString::from(format!("gallery-check-{key}")))
            .checked(selected)
            .accessibility_label(check_label)
            .on_change(move |_, _, _, cx| {
                let _ = page.update(cx, |page, cx| page.toggle(key.clone(), cx));
            });
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(toggle)
            .child(
                div()
                    .absolute()
                    .top(px(12.))
                    .left(px(12.))
                    .occlude()
                    .child(checkbox),
            )
    }

    /// The thumbnail, or the icon of everything that is not a picture (or whose picture failed).
    fn picture(&self, entry: &GalleryEntryDto, cx: &Context<Self>) -> AnyElement {
        let muted = cx.palette().muted_foreground;
        let glyph = move |name| sized_icon(name, px(40.)).text_color(muted);
        let name = match (entry.kind, entry.media) {
            (GalleryEntryKindDto::Directory, _) => Lucide::Folder,
            (_, GalleryMediaKindDto::Video) => Lucide::Film,
            (_, GalleryMediaKindDto::Audio) => Lucide::FileAudio,
            (_, GalleryMediaKindDto::Model3d) => Lucide::Box,
            (_, GalleryMediaKindDto::Other) => Lucide::File,
            (_, GalleryMediaKindDto::Image) => match self.thumbs.get(entry) {
                Some(Thumb::Ready(image)) => {
                    return img(image.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain)
                        .with_fallback(move || {
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(glyph(Lucide::ImageOff))
                                .into_any_element()
                        })
                        // Animated pictures keep their frame under this id.
                        .id(SharedString::from(format!(
                            "gallery-thumb-{}",
                            entry.location.path
                        )))
                        .into_any_element();
                }
                Some(Thumb::Failed) => Lucide::ImageOff,
                Some(Thumb::Loading) | None => return div().into_any_element(),
            },
        };
        glyph(name).into_any_element()
    }

    /// A click selects, with Ctrl or Cmd it toggles, a double click or Enter opens, Space
    /// toggles.
    fn activate(
        &mut self,
        entry: &GalleryEntryDto,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = format::key_of(&entry.location);
        if let ClickEvent::Keyboard(press) = event {
            match press.button {
                KeyboardButton::Enter => self.open(entry, window, cx),
                KeyboardButton::Space => self.toggle(key, cx),
            }
            return;
        }
        let modifiers = event.modifiers();
        if modifiers.control || modifiers.platform {
            self.toggle(key, cx);
        } else {
            self.select(key, cx);
        }
        if event.click_count() == 2 {
            self.open(entry, window, cx);
        }
    }
}
