//! `folder-nav.tsx`: the Input / Output toggle and the breadcrumb.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{App, Role, SharedString, Window, div, px};
use presentation::ipc::gallery_dto::{GalleryAreaDto, GalleryLocationDto};

use super::format;
use crate::shared::{
    i18n::t,
    theme::PaletteExt as _,
    ui::{Button, Lucide, ToggleGroup, ToggleVariant, sized_icon},
};

type Go = Rc<dyn Fn(String, &mut Window, &mut App)>;

fn area_value(area: GalleryAreaDto) -> &'static str {
    match area {
        GalleryAreaDto::Input => "input",
        GalleryAreaDto::Output => "output",
    }
}

fn area_label(area: GalleryAreaDto, cx: &App) -> SharedString {
    match area {
        GalleryAreaDto::Input => t(cx, "gallery.area.input"),
        GalleryAreaDto::Output => t(cx, "gallery.area.output"),
    }
}

/// Choosing the active side again keeps it selected.
pub fn area_toggle<F: Fn(GalleryAreaDto, &mut Window, &mut App) + 'static>(
    id: &'static str,
    area: GalleryAreaDto,
    on_change: F,
    cx: &App,
) -> impl IntoElement + use<F> {
    let toggle = ToggleGroup::new(id)
        .variant(ToggleVariant::Outline)
        .item("input", area_label(GalleryAreaDto::Input, cx))
        .item("output", area_label(GalleryAreaDto::Output, cx))
        .value(area_value(area))
        .on_change(move |value, window, cx| {
            let area = match value.as_ref() {
                "input" => GalleryAreaDto::Input,
                "output" => GalleryAreaDto::Output,
                _ => return,
            };
            on_change(area, window, cx);
        });
    div()
        .id(SharedString::from(format!("{id}-group")))
        .role(Role::Group)
        .aria_label(t(cx, "gallery.area"))
        .child(toggle)
}

/// The area root followed by one button per folder on the way down to the location.
pub fn breadcrumb<F: Fn(String, &mut Window, &mut App) + 'static>(
    id: &'static str,
    location: &GalleryLocationDto,
    on_navigate: F,
    cx: &App,
) -> impl IntoElement + use<F> {
    let go: Go = Rc::new(on_navigate);
    let muted = cx.palette().muted_foreground;
    let segments = format::segments(&location.path);
    let crumb = |key: String, label: SharedString, target: String| {
        let go = go.clone();
        Button::new(SharedString::from(key))
            .ghost()
            .sm()
            .label(label)
            .on_click(move |_, window, cx| go(target.clone(), window, cx))
    };
    let mut trail = div()
        .id(SharedString::from(id))
        .role(Role::Navigation)
        .aria_label(t(cx, "gallery.breadcrumb"))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1()
        .child(crumb(
            format!("{id}-root"),
            area_label(location.area, cx),
            String::new(),
        ));
    for (index, segment) in segments.iter().enumerate() {
        let target = segments[..=index].join("/");
        trail = trail.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(sized_icon(Lucide::ChevronRight, px(14.)).text_color(muted))
                .child(crumb(
                    format!("{id}-{target}"),
                    (*segment).to_owned().into(),
                    target,
                )),
        );
    }
    trail
}
