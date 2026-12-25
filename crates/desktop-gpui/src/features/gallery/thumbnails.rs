//! The pictures of the tiles near the viewport. Decoded images are released when their tiles
//! scroll far away, as a browser does with offscreen lazy images.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

use gpui_kit::{App, Context, Image, ImageFormat, Task, Window};
use presentation::{
    ipc::{
        error::IpcError,
        gallery_dto::{GalleryEntryDto, GalleryEntryKindDto, GalleryMediaKindDto},
    },
    runtime,
};

use super::{GalleryPage, format};
use crate::shared::backend::{Backend, internal_error};

/// The largest file read for a tile.
const TILE_LIMIT: u64 = 64 * 1024 * 1024;
/// Rows kept loaded above and below the visible ones.
const OVERSCAN: usize = 3;

#[derive(Clone)]
pub enum Thumb {
    Loading,
    Ready(Arc<Image>),
    Failed,
}

#[derive(Default)]
pub struct Thumbnails {
    items: HashMap<String, Thumb>,
    /// The entry range and listing revision last asked for.
    wanted: Option<(Range<usize>, u64)>,
}

impl Thumbnails {
    pub fn get(&self, entry: &GalleryEntryDto) -> Option<&Thumb> {
        self.items.get(&thumb_key(entry))
    }
}

fn thumb_key(entry: &GalleryEntryDto) -> String {
    // A new revision is a new file, so a failed thumbnail is tried again.
    format!("{}:{}", format::key_of(&entry.location), entry.revision)
}

pub fn is_picture(entry: &GalleryEntryDto) -> bool {
    entry.kind == GalleryEntryKindDto::File && entry.media == GalleryMediaKindDto::Image
}

/// Frees what GPUI keeps for an image: the decoded frames and their textures.
pub fn release(image: &Arc<Image>, window: &mut Window, cx: &mut App) {
    if let Some(frames) = image.clone().get_render_image(window, cx) {
        cx.drop_image(frames, Some(window));
    }
    image.clone().remove_asset(cx);
}

impl GalleryPage {
    /// Called while the grid lays out; the loading itself happens after the frame.
    pub(super) fn want_thumbnails(
        &mut self,
        visible: Range<usize>,
        columns: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let wanted = Some((visible.clone(), self.revision));
        if self.thumbs.wanted == wanted {
            return;
        }
        self.thumbs.wanted = wanted;
        cx.defer_in(window, move |page, window, cx| {
            page.load_thumbnails(visible, columns * OVERSCAN, window, cx)
        });
    }

    fn load_thumbnails(
        &mut self,
        visible: Range<usize>,
        overscan: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = self
            .data
            .as_ref()
            .map(|data| data.entries.as_slice())
            .unwrap_or_default();
        let end = (visible.end + overscan).min(entries.len());
        let start = visible.start.saturating_sub(overscan).min(end);
        let near: Vec<(String, GalleryEntryDto)> = entries[start..end]
            .iter()
            .filter(|entry| is_picture(entry))
            .map(|entry| (thumb_key(entry), entry.clone()))
            .collect();
        let keep: HashSet<&String> = near.iter().map(|(key, _)| key).collect();
        self.thumbs.items.retain(|key, thumb| {
            let kept = keep.contains(key);
            if !kept && let Thumb::Ready(image) = thumb {
                release(image, window, cx);
            }
            kept
        });
        for (key, entry) in near {
            if self.thumbs.items.contains_key(&key) {
                continue;
            }
            self.thumbs.items.insert(key.clone(), Thumb::Loading);
            let task = read_image(&entry, TILE_LIMIT, cx);
            cx.spawn(async move |this, cx| {
                let image = task.await;
                let _ = this.update(cx, |page, cx| {
                    // Scrolled away meanwhile: the picture is not wanted any more.
                    if let Some(thumb) = page.thumbs.items.get_mut(&key) {
                        *thumb = image.map_or(Thumb::Failed, Thumb::Ready);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    pub(super) fn release_thumbnails(&mut self, window: &mut Window, cx: &mut App) {
        for (_, thumb) in self.thumbs.items.drain() {
            if let Thumb::Ready(image) = thumb {
                release(&image, window, cx);
            }
        }
        self.thumbs.wanted = None;
    }
}

/// Reads a picture through the backend, which alone opens files.
pub fn read_image(
    entry: &GalleryEntryDto,
    limit: u64,
    cx: &App,
) -> Task<Result<Arc<Image>, IpcError>> {
    let location = entry.location.clone();
    let extension = format::extension_of(&entry.name).to_ascii_lowercase();
    Backend::call(cx, move |state| async move {
        let format = match extension.as_str() {
            ".png" => ImageFormat::Png,
            ".jpg" | ".jpeg" => ImageFormat::Jpeg,
            ".webp" => ImageFormat::Webp,
            ".gif" => ImageFormat::Gif,
            ".bmp" => ImageFormat::Bmp,
            ".tiff" | ".tif" => ImageFormat::Tiff,
            _ => return Err(internal_error()),
        };
        let mut media = state
            .services()?
            .gallery
            .open_media
            .execute(&location.into_domain()?)
            .await?;
        if media.len() > limit {
            return Err(internal_error());
        }
        runtime::spawn_blocking(move || {
            let mut buffer = vec![0; media.len() as usize];
            let mut offset = 0;
            while offset < buffer.len() {
                match media.read_at(offset as u64, &mut buffer[offset..]) {
                    Ok(0) => return Err(internal_error()),
                    Ok(read) => offset += read,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => return Err(internal_error()),
                }
            }
            Ok(Arc::new(Image::from_bytes(format, buffer)))
        })
        .await
        .map_err(|_| internal_error())?
    })
}
