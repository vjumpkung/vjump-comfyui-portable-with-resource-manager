//! Ports of the React tests that need no filesystem: the listing is stood in for, and every
//! backend command fails because the application state has no install root.

use std::{path::PathBuf, sync::Arc, time::Duration};

use application::settings::{
    CredentialBackend, CredentialPresence, CredentialStore, CredentialStoreError,
    PendingCredentialRef,
};
use async_trait::async_trait;
use domain::settings::CredentialKind;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, Context, ElementId, Entity, Modifiers, MouseMoveEvent, PlatformInput, ScrollDelta,
    ScrollEvent, TestAppContext, Window, WindowHandle, base::Root, div, point, px,
};
use presentation::{
    ipc::{
        error::IpcError,
        gallery_dto::{
            GalleryAreaDto, GalleryBatchReportDto, GalleryEntryDto, GalleryEntryKindDto,
            GalleryItemOutcomeDto, GalleryItemResultDto, GalleryListingDto, GalleryLocationDto,
            GalleryMediaKindDto,
        },
    },
    picker::FilePicker,
    state::{AppState, RecoveryInfo},
};

use super::{GalleryPage, actions, format, grid};
use crate::shared::backend::Backend;

struct Offline;
#[async_trait]
impl FilePicker for Offline {
    async fn pick_folder(&self, _: Option<String>) -> Option<PathBuf> {
        unreachable!()
    }
    async fn pick_file(&self, _: Option<String>, _: Vec<String>) -> Option<PathBuf> {
        unreachable!()
    }
}
#[async_trait]
impl CredentialStore for Offline {
    async fn commit(
        &self,
        _: CredentialKind,
        _: PendingCredentialRef,
    ) -> Result<(), CredentialStoreError> {
        unreachable!()
    }
    async fn clear(&self, _: CredentialKind) -> Result<(), CredentialStoreError> {
        unreachable!()
    }
    async fn status(&self, _: CredentialKind) -> Result<CredentialPresence, CredentialStoreError> {
        Ok(CredentialPresence::NotSet)
    }
    fn backend(&self) -> CredentialBackend {
        CredentialBackend::SessionMemory
    }
}

fn location(path: &str) -> GalleryLocationDto {
    GalleryLocationDto {
        area: GalleryAreaDto::Input,
        path: path.into(),
    }
}

fn entry(name: &str, kind: GalleryEntryKindDto) -> GalleryEntryDto {
    GalleryEntryDto {
        location: location(name),
        revision: "1".into(),
        name: name.into(),
        kind,
        media: GalleryMediaKindDto::Other,
        size_bytes: (kind == GalleryEntryKindDto::File).then_some(2048.),
        modified_ms: None,
    }
}

fn folder(name: &str) -> GalleryEntryDto {
    entry(name, GalleryEntryKindDto::Directory)
}

fn file(name: &str) -> GalleryEntryDto {
    entry(name, GalleryEntryKindDto::File)
}

/// The page inside a scrolling area that is itself taller than the window, as in the shell.
struct Shelf(Entity<GalleryPage>);
impl Render for Shelf {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .overflow_y_scrollbar()
            .child(div().h(px(4000.)).child(self.0.clone()))
    }
}

fn gallery(
    cx: &mut TestAppContext,
    entries: Vec<GalleryEntryDto>,
) -> (WindowHandle<Root>, Entity<GalleryPage>) {
    gallery_in(cx, entries, false)
}

fn gallery_in(
    cx: &mut TestAppContext,
    entries: Vec<GalleryEntryDto>,
    shelved: bool,
) -> (WindowHandle<Root>, Entity<GalleryPage>) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        crate::init(cx);
        let state = AppState::new(
            Err(RecoveryInfo {
                code: "root_missing".into(),
                message: "offline".into(),
                root: None,
            }),
            Arc::new(Offline),
            Default::default(),
            Arc::new(Offline),
            PathBuf::new(),
        );
        Backend::install(Arc::new(state), cx);
    });
    let mut page = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| GalleryPage::new(Default::default(), window, cx));
        page = Some(view.clone());
        if shelved {
            Root::new(cx.new(|_| Shelf(view)), window, cx)
        } else {
            Root::new(view, window, cx)
        }
    });
    let page = page.expect("page");
    let listing = GalleryListingDto {
        directory: location(""),
        entries,
        warnings: Vec::new(),
    };
    cx.update(|cx| page.update(cx, |page, cx| page.set_listing(listing, cx)));
    cx.run_until_parked();
    (window, page)
}

/// Draws the window, acts on it and lets the effects settle.
fn act<R>(
    cx: &mut TestAppContext,
    window: WindowHandle<Root>,
    action: impl FnOnce(&mut Window, &mut App) -> R,
) -> R {
    let result = cx
        .update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
            action(window, cx)
        })
        .expect("window");
    cx.run_until_parked();
    result
}

fn click(cx: &mut TestAppContext, window: WindowHandle<Root>, id: &'static str) {
    act(cx, window, |window, cx| window.click(id, cx));
}

fn shows(cx: &mut TestAppContext, window: WindowHandle<Root>, id: &'static str) -> bool {
    act(cx, window, |window, _| window.try_find(id).is_some())
}

/// Lets a backend command answer from its runtime.
fn settle(cx: &mut TestAppContext) {
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(10));
        cx.run_until_parked();
    }
}

fn selected(cx: &mut TestAppContext, page: &Entity<GalleryPage>) -> Vec<String> {
    cx.update(|cx| {
        page.read(cx)
            .chosen()
            .into_iter()
            .map(|entry| entry.name)
            .collect()
    })
}

fn previewed(cx: &mut TestAppContext, page: &Entity<GalleryPage>) -> Option<String> {
    cx.update(|cx| {
        let preview = page.read(cx).preview.as_ref()?.upgrade()?;
        Some(preview.read(cx).entry.name.clone())
    })
}

#[test]
fn sizes_use_binary_units() {
    assert_eq!(format::bytes(None), "0 B");
    assert_eq!(format::bytes(Some(-1.)), "0 B");
    assert_eq!(format::bytes(Some(33.)), "33 B");
    assert_eq!(format::bytes(Some(61_030.)), "59.6 KiB");
    assert_eq!(format::bytes(Some(3. * 1024. * 1024.)), "3.0 MiB");
}

#[test]
fn keys_and_paths_keep_area_and_unicode() {
    assert_eq!(format::key_of(&location("ไทย/a.b")), "input:ไทย/a.b");
    assert_eq!(format::segments("ไทย/a.b"), ["ไทย", "a.b"]);
    assert_eq!(format::base_name("ไทย/a.b"), "a.b");
    assert_eq!(format::extension_of("a.tar.gz"), ".gz");
    assert_eq!(format::extension_of(".hidden"), "");
    let refs = format::entry_refs(&[file("a.txt")]);
    assert_eq!(refs[0].revision, "1");
}

#[test]
fn the_grid_fits_columns_beside_its_scrollbar() {
    let short = grid::layout(6, Some(928.), 520.);
    assert_eq!((short.columns, short.rows, short.gutter), (5, 2, 0.));
    assert_eq!(short.height, 416.);
    let tall = grid::layout(16, Some(928.), 520.);
    assert_eq!((tall.columns, tall.rows, tall.gutter), (5, 4, 10.));
    assert_eq!(tall.height, 520.);
    assert_eq!(grid::layout(9, None, 520.).columns, 4);
}

#[gpui_kit::test]
fn a_report_names_what_failed(cx: &mut TestAppContext) {
    cx.update(crate::init);
    let result = |name: &str, outcome, error: Option<IpcError>| GalleryItemResultDto {
        source: location(name),
        destination: None,
        outcome,
        error,
    };
    let mut results = vec![result("sub/ok.png", GalleryItemOutcomeDto::Succeeded, None)];
    for index in 0..6 {
        results.push(result(
            &format!("sub/{index}.png"),
            GalleryItemOutcomeDto::Failed,
            Some(IpcError::new("gallery_conflict", "Exists.")),
        ));
    }
    let report = GalleryBatchReportDto { results };
    let summary = cx.update(|cx| actions::summarize(&report, actions::Batch::Move, cx));
    assert!(summary.success.is_some());
    assert!(summary.info.is_none());
    let (_, lines) = summary.problems.expect("problems");
    assert!(lines.starts_with("0.png: Exists.; 1.png: Exists."));
    assert!(!lines.contains("5.png"));

    let unchanged = GalleryBatchReportDto {
        results: vec![result("a", GalleryItemOutcomeDto::Unchanged, None)],
    };
    let summary = cx.update(|cx| actions::summarize(&unchanged, actions::Batch::Copy, cx));
    assert!(summary.info.is_some() && summary.success.is_none() && summary.problems.is_none());
}

#[gpui_kit::test]
fn a_click_selects_one_and_ctrl_click_adds(cx: &mut TestAppContext) {
    let (window, page) = gallery(cx, vec![file("a.txt"), file("b.txt")]);
    click(cx, window, "gallery-tile-input:a.txt");
    click(cx, window, "gallery-tile-input:b.txt");
    assert_eq!(selected(cx, &page), ["b.txt"]);
    act(cx, window, |window, cx| {
        let control = Modifiers {
            control: true,
            ..Default::default()
        };
        window.click_with_modifiers("gallery-tile-input:a.txt", control, cx)
    });
    assert_eq!(selected(cx, &page), ["a.txt", "b.txt"]);
    // Renaming needs exactly one entry.
    click(cx, window, "gallery-rename");
    assert!(!shows(cx, window, "gallery-rename-submit"));
}

#[gpui_kit::test]
fn space_toggles_and_a_double_click_enters_a_folder(cx: &mut TestAppContext) {
    let (window, page) = gallery(cx, vec![folder("sub"), file("a.txt")]);
    click(cx, window, "gallery-tile-input:a.txt");
    act(cx, window, |window, cx| window.press("space", cx));
    assert!(selected(cx, &page).is_empty());
    act(cx, window, |window, cx| {
        window.double_click("gallery-tile-input:sub", cx)
    });
    cx.update(|cx| {
        assert_eq!(page.read(cx).dir, location("sub"));
        assert!(page.read(cx).selected.is_empty());
    });
    assert!(shows(cx, window, "gallery-crumb-sub"));
}

#[gpui_kit::test]
fn changing_the_area_drops_the_selection(cx: &mut TestAppContext) {
    let (window, page) = gallery(cx, vec![file("a.txt")]);
    click(cx, window, "gallery-tile-input:a.txt");
    act(cx, window, |window, cx| {
        let group = Arc::new(ElementId::from("gallery-area"));
        window.click(ElementId::NamedChild(group, "output".into()), cx)
    });
    cx.update(|cx| {
        assert_eq!(page.read(cx).dir.area, GalleryAreaDto::Output);
        assert!(page.read(cx).selected.is_empty());
    });
}

#[gpui_kit::test]
fn the_preview_steps_over_folders_with_the_arrows(cx: &mut TestAppContext) {
    let entries = vec![folder("sub"), file("a.txt"), file("b.txt")];
    let (window, page) = gallery(cx, entries);
    click(cx, window, "gallery-tile-input:a.txt");
    act(cx, window, |window, cx| window.press("enter", cx));
    assert_eq!(previewed(cx, &page).as_deref(), Some("a.txt"));
    act(cx, window, |window, cx| window.press("left", cx));
    assert_eq!(previewed(cx, &page).as_deref(), Some("a.txt"));
    act(cx, window, |window, cx| window.press("right", cx));
    assert_eq!(previewed(cx, &page).as_deref(), Some("b.txt"));
    click(cx, window, "gallery-preview-previous");
    assert_eq!(previewed(cx, &page).as_deref(), Some("a.txt"));
}

#[gpui_kit::test]
fn a_refused_rename_stays_open(cx: &mut TestAppContext) {
    let (window, _page) = gallery(cx, vec![file("a.txt")]);
    click(cx, window, "gallery-tile-input:a.txt");
    click(cx, window, "gallery-rename");
    // The stem is selected, so typing replaces it.
    act(cx, window, |window, cx| window.input("z", cx));
    click(cx, window, "gallery-rename-submit");
    settle(cx);
    assert!(shows(cx, window, "gallery-rename-submit"));
}

#[gpui_kit::test]
fn a_transfer_lists_folders_only_and_a_double_click_enters(cx: &mut TestAppContext) {
    let (window, _page) = gallery(cx, vec![folder("sub"), file("a.txt")]);
    click(cx, window, "gallery-tile-input:a.txt");
    click(cx, window, "gallery-copy");
    assert!(shows(cx, window, "gallery-folder-input:sub"));
    assert!(!shows(cx, window, "gallery-folder-input:a.txt"));
    click(cx, window, "gallery-folder-input:sub");
    assert!(!shows(cx, window, "gallery-transfer-crumb-sub"));
    act(cx, window, |window, cx| {
        window.double_click("gallery-folder-input:sub", cx)
    });
    assert!(shows(cx, window, "gallery-transfer-crumb-sub"));
}

#[gpui_kit::test]
fn a_delete_that_cannot_be_planned_only_closes(cx: &mut TestAppContext) {
    let (window, _page) = gallery(cx, vec![file("a.txt")]);
    click(cx, window, "gallery-tile-input:a.txt");
    click(cx, window, "gallery-delete");
    settle(cx);
    assert!(shows(cx, window, "gallery-delete-close"));
    assert!(!shows(cx, window, "gallery-delete-confirm"));
}

#[gpui_kit::test]
fn a_thousand_entries_mount_only_the_visible_rows(cx: &mut TestAppContext) {
    let entries = (0..1000).map(|i| file(&format!("f{i}.txt"))).collect();
    let (window, _page) = gallery(cx, entries);
    assert!(shows(cx, window, "gallery-tile-input:f0.txt"));
    assert!(!shows(cx, window, "gallery-tile-input:f999.txt"));
}

#[gpui_kit::test]
fn the_wheel_scrolls_the_grid_inside_a_scrolling_page(cx: &mut TestAppContext) {
    let entries = (0..1000).map(|i| file(&format!("f{i}.txt"))).collect();
    let (window, page) = gallery_in(cx, entries, true);
    // The grid measures itself during the first frames.
    shows(cx, window, "gallery-tile-input:f0.txt");
    act(cx, window, |window, cx| {
        let position = window.find("gallery-tile-input:f0.txt").bounds().center();
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                ..Default::default()
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::Scroll(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.), px(-500.))),
                ..Default::default()
            }),
            cx,
        );
    });
    cx.update(|cx| {
        let offset = page.read(cx).scroll.0.borrow().base_handle.offset();
        assert!(offset.y < px(0.), "the grid did not scroll: {offset:?}");
    });
}
