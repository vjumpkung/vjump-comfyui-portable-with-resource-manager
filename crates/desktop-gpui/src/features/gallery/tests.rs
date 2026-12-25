//! Ports of the React tests that need no filesystem: the listing is stood in for, and every
//! backend command fails because the application state has no install root.

use std::{io::Cursor, path::PathBuf, sync::Arc, time::Duration};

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
    App, Bounds, Context, ElementId, Entity, ImageFormat, Modifiers, MouseMoveEvent, ObjectFit,
    Pixels, PlatformInput, RenderImage, ScrollDelta, ScrollEvent, Size, SvgRenderer,
    TestAppContext, TestSupportExt as _, Window, WindowHandle, base::Root, div, img, point, px,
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

use super::{
    GalleryPage, actions, format, grid,
    preview::Preview,
    thumbnails::{self, Picture, Thumb},
};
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

fn picture(name: &str) -> GalleryEntryDto {
    GalleryEntryDto {
        media: GalleryMediaKindDto::Image,
        ..file(name)
    }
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

/// Waits until every wanted thumbnail has been read.
fn read_all(cx: &mut TestAppContext, page: &Entity<GalleryPage>) {
    for _ in 0..1000 {
        cx.run_until_parked();
        let done = cx.update(|cx| {
            let thumbs = &page.read(cx).thumbs;
            thumbs.reading == 0 && thumbs.queue.is_empty()
        });
        if done {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the thumbnails were not read");
}

/// The names of the pictures waiting to be read, the next one first.
fn queued(page: &GalleryPage) -> Vec<String> {
    page.thumbs
        .queue
        .iter()
        .map(|(_, entry)| entry.name.clone())
        .collect()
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

#[gpui_kit::test]
fn thumbnails_not_yet_read_give_way_to_where_the_grid_is_now(cx: &mut TestAppContext) {
    let entries = (0..1000).map(|i| picture(&format!("f{i}.png"))).collect();
    let (_window, page) = gallery(cx, entries);
    read_all(cx, &page);
    cx.update(|cx| {
        page.update(cx, |page, cx| {
            page.load_thumbnails(100..120, 0, cx);
            let reading = page.thumbs.reading;
            assert!(reading > 0);
            page.load_thumbnails(500..520, 0, cx);
            assert_eq!(page.thumbs.reading, reading);
            let expected: Vec<String> = (500..520).map(|i| format!("f{i}.png")).collect();
            assert_eq!(queued(page), expected);
            assert!(page.thumbs.items.is_empty());
        })
    });
    read_all(cx, &page);
    cx.update(|cx| {
        let items = &page.read(cx).thumbs.items;
        assert_eq!(items.len(), 20);
        assert!(items.values().all(|thumb| matches!(thumb, Thumb::Failed)));
    });
}

#[gpui_kit::test]
fn thumbnails_are_queued_visible_first_then_below_then_above(cx: &mut TestAppContext) {
    let entries = (0..1000).map(|i| picture(&format!("f{i}.png"))).collect();
    let (_window, page) = gallery(cx, entries);
    read_all(cx, &page);
    cx.update(|cx| {
        page.update(cx, |page, cx| {
            // Keeps every reader busy, so the whole order stays in the queue.
            page.load_thumbnails(100..120, 0, cx);
            page.load_thumbnails(500..504, 3, cx);
            let expected = [500, 501, 502, 503, 504, 505, 506, 499, 498, 497];
            assert_eq!(queued(page), expected.map(|i| format!("f{i}.png")));
        })
    });
}

#[gpui_kit::test]
fn leaving_a_folder_forgets_its_thumbnails(cx: &mut TestAppContext) {
    let entries = (0..1000).map(|i| picture(&format!("f{i}.png"))).collect();
    let (_window, page) = gallery(cx, entries);
    read_all(cx, &page);
    cx.update(|cx| {
        page.update(cx, |page, cx| {
            page.load_thumbnails(100..120, 0, cx);
            let reading = page.thumbs.reading;
            assert!(reading > 0);
            assert!(!page.thumbs.queue.is_empty());
            assert!(!page.thumbs.items.is_empty());
            page.navigate(location("sub"), cx);
            assert!(page.thumbs.queue.is_empty());
            assert!(page.thumbs.items.is_empty());
            assert_eq!(page.thumbs.reading, reading);
        })
    });
    read_all(cx, &page);
    cx.update(|cx| {
        let thumbs = &page.read(cx).thumbs;
        assert_eq!(thumbs.reading, 0);
        assert!(thumbs.items.is_empty());
    });
}

/// A picture of this size as the preview gets it: whole, or with `fit` the tile's small one.
fn decoded(width: u32, height: u32, fit: Option<(u32, u32)>) -> Picture {
    let mut bytes = Cursor::new(Vec::new());
    image::RgbaImage::new(width, height)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("png");
    let svg = SvgRenderer::new(Arc::new(()));
    thumbnails::decode(ImageFormat::Png, bytes.into_inner(), fit, svg).expect("decoded")
}

/// Shows `picture` in the open preview. Returns where it is drawn within its box, and the size
/// of that box.
fn placed(
    cx: &mut TestAppContext,
    window: WindowHandle<Root>,
    preview: &Entity<Preview>,
    picture: &Picture,
) -> (Bounds<Pixels>, Size<Pixels>) {
    cx.update(|cx| {
        preview.update(cx, |preview, cx| {
            preview.image = Some(Thumb::Ready(picture.clone()));
            cx.notify();
        })
    });
    act(cx, window, |window, _| {
        let mut image = window.find("gallery-preview-image").bounds();
        let around = window.find("gallery-preview-box").bounds();
        image.origin -= around.origin;
        (image, around.size)
    })
}

/// A box like the preview's, around a picture left to size itself.
struct Unsized(Arc<RenderImage>, Size<Pixels>);
impl Render for Unsized {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .w(self.1.width)
            .h(self.1.height)
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(
                img(self.0.clone())
                    .max_w_full()
                    .max_h_full()
                    .object_fit(ObjectFit::Contain)
                    .id("unsized-image")
                    .test_support(),
            )
    }
}

#[gpui_kit::test]
fn the_stand_in_takes_the_space_the_whole_picture_will_take(cx: &mut TestAppContext) {
    let (window, page) = gallery(cx, vec![picture("a.png")]);
    click(cx, window, "gallery-tile-input:a.png");
    act(cx, window, |window, cx| window.press("enter", cx));
    let preview = cx
        .update(|cx| page.read(cx).preview.as_ref()?.upgrade())
        .expect("preview");
    // The offline read fails; after that nothing replaces the pictures shown here.
    for _ in 0..1000 {
        cx.run_until_parked();
        if cx.update(|cx| matches!(preview.read(cx).image, Some(Thumb::Failed))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    cx.update(|cx| assert!(matches!(preview.read(cx).image, Some(Thumb::Failed))));

    for (width, height) in [
        // Smaller than the box.
        (600, 400),
        // Wide and tall, past the box both ways and then one way only.
        (3000, 1000),
        (1000, 3000),
        (3000, 500),
        (300, 2000),
        // Small enough for the tile to hold it whole.
        (400, 300),
    ] {
        let small = decoded(width, height, Some(thumbnails::TILE_SIZE));
        let whole = decoded(width, height, None);
        let (stand_in, _) = placed(cx, window, &preview, &small);
        let (shown, around) = placed(cx, window, &preview, &whole);
        assert_eq!(stand_in, shown, "{width}x{height}");
        assert!(around.width > px(600.) && around.height > px(400.));

        let plain = cx.add_window(|_, _| Unsized(whole.image.clone(), around));
        let plain = cx
            .update_window(plain.into(), |_, window, cx| {
                window.render_frame(cx);
                window.find("unsized-image").bounds()
            })
            .expect("window");
        assert_eq!(shown, plain, "{width}x{height}");
    }
}
