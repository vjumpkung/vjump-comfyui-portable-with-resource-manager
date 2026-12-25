//! The pictures of the tiles near the viewport. Decoded images are released when their tiles
//! scroll far away, as a browser does with offscreen lazy images.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    ops::Range,
    sync::Arc,
};

use gpui_kit::{
    App, Context, Image, ImageFormat, Pixels, RenderImage, Size, SvgRenderer, Task, Window, px,
};
use image::{DynamicImage, Frame, RgbaImage};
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
/// Twice the picture area of a tile, so pictures stay sharp on scaled displays.
pub(super) const TILE_SIZE: (u32, u32) = (340, 260);
/// Pictures up to this side stay whole: GPUI packs them into shared textures.
const SMALL_SIDE: u32 = 512;

#[derive(Clone)]
pub enum Thumb {
    Loading,
    Ready(Picture),
    Failed,
}

#[derive(Clone)]
pub struct Picture {
    pub image: Arc<RenderImage>,
    /// The size of the file's picture, also when `image` is a smaller one.
    pub size: Size<Pixels>,
}

#[derive(Default)]
pub struct Thumbnails {
    pub(super) items: HashMap<String, Thumb>,
    /// Wanted pictures whose reading has not started, the next one first.
    pub(super) queue: VecDeque<(String, GalleryEntryDto)>,
    /// Pictures being read, including those no longer wanted.
    pub(super) reading: usize,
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

/// Half the processors at most, so that drawing always finds a free one.
fn readers() -> usize {
    std::thread::available_parallelism().map_or(1, |count| (count.get() / 2).clamp(1, 4))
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
        cx.defer_in(window, move |page, _, cx| {
            page.load_thumbnails(visible, columns * OVERSCAN, cx)
        });
    }

    pub(super) fn load_thumbnails(
        &mut self,
        visible: Range<usize>,
        overscan: usize,
        cx: &mut Context<Self>,
    ) {
        let entries = self
            .data
            .as_ref()
            .map(|data| data.entries.as_slice())
            .unwrap_or_default();
        let end = (visible.end + overscan).min(entries.len());
        let first = visible.start.min(end);
        let start = first.saturating_sub(overscan);
        // What is on screen comes first, then the rows below it, then those above.
        let near: Vec<(String, GalleryEntryDto)> = (first..end)
            .chain((start..first).rev())
            .map(|index| &entries[index])
            .filter(|entry| is_picture(entry))
            .map(|entry| (thumb_key(entry), entry.clone()))
            .collect();
        let keep: HashSet<&String> = near.iter().map(|(key, _)| key).collect();
        // GPUI frees the texture of a dropped picture.
        self.thumbs.items.retain(|key, _| keep.contains(key));
        let items = &self.thumbs.items;
        let queue = near
            .into_iter()
            .filter(|(key, _)| !items.contains_key(key))
            .collect();
        self.thumbs.queue = queue;
        self.read_thumbnails(cx);
    }

    /// Reads the next pictures, a few at a time. What scrolls away before its turn is never read.
    fn read_thumbnails(&mut self, cx: &mut Context<Self>) {
        while self.thumbs.reading < readers()
            && let Some((key, entry)) = self.thumbs.queue.pop_front()
        {
            self.thumbs.reading += 1;
            self.thumbs.items.insert(key.clone(), Thumb::Loading);
            let task = read_image(&entry, TILE_LIMIT, Some(TILE_SIZE), cx);
            cx.spawn(async move |this, cx| {
                let image = task.await;
                let _ = this.update(cx, |page, cx| {
                    page.thumbs.reading -= 1;
                    // Gone: scrolled away. Not loading: an earlier read of it already answered.
                    if let Some(thumb) = page.thumbs.items.get_mut(&key)
                        && matches!(thumb, Thumb::Loading)
                    {
                        *thumb = image.map_or(Thumb::Failed, Thumb::Ready);
                        cx.notify();
                    }
                    page.read_thumbnails(cx);
                });
            })
            .detach();
        }
    }
}

/// Reads a picture through the backend, which alone opens files. With `fit`, a large picture
/// is shrunk to fit those bounds.
pub fn read_image(
    entry: &GalleryEntryDto,
    limit: u64,
    fit: Option<(u32, u32)>,
    cx: &App,
) -> Task<Result<Picture, IpcError>> {
    let location = entry.location.clone();
    let extension = format::extension_of(&entry.name).to_ascii_lowercase();
    let svg = cx.svg_renderer();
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
            decode(format, buffer, fit, svg)
        })
        .await
        .map_err(|_| internal_error())?
    })
}

pub(super) fn decode(
    format: ImageFormat,
    bytes: Vec<u8>,
    fit: Option<(u32, u32)>,
    svg: SvgRenderer,
) -> Result<Picture, IpcError> {
    let image = Image::from_bytes(format, bytes)
        .to_image_data(svg)
        .map_err(|error| {
            tracing::error!("Failed to decode a picture: {error:#}");
            internal_error()
        })?;
    // One logical pixel per picture pixel, as `img` draws a decoded picture.
    let size = image.size(0).map(|side| px(u32::from(side) as f32));
    let image = match fit {
        Some(bounds) => shrink(image, bounds),
        None => image,
    };
    Ok(Picture { image, size })
}

/// Scales every frame down to fit the bounds. Delays are kept, so animations still play.
fn shrink(image: Arc<RenderImage>, (width, height): (u32, u32)) -> Arc<RenderImage> {
    let size = image.size(0).map(u32::from);
    if size.width.max(size.height) <= SMALL_SIDE {
        return image;
    }
    let frames: Vec<Frame> = (0..image.frame_count())
        .filter_map(|index| {
            let pixels = image.as_bytes(index)?.to_vec();
            let frame = RgbaImage::from_raw(size.width, size.height, pixels)?;
            // The pixels are BGRA. The channels are averaged alike, so their order stays.
            let small = DynamicImage::from(frame)
                .thumbnail(width, height)
                .into_rgba8();
            Some(Frame::from_parts(small, 0, 0, image.delay(index)))
        })
        .collect();
    Arc::new(RenderImage::new(frames))
}

#[cfg(test)]
mod tests {
    use std::{io::Cursor, sync::Arc};

    use gpui_kit::{ImageFormat, RenderImage, Size, SvgRenderer, px};
    use image::{Delay, Frame, Rgba, RgbaImage};
    use presentation::ipc::error::IpcError;

    use super::{Picture, TILE_SIZE, decode, shrink};

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        RgbaImage::from_pixel(width, height, Rgba([200, 100, 50, 128]))
            .write_to(&mut bytes, image::ImageFormat::Png)
            .expect("png");
        bytes.into_inner()
    }

    fn read(bytes: Vec<u8>, fit: Option<(u32, u32)>) -> Result<Picture, IpcError> {
        decode(ImageFormat::Png, bytes, fit, SvgRenderer::new(Arc::new(())))
    }

    fn size(image: &RenderImage, frame: usize) -> (u32, u32) {
        let size = image.size(frame);
        (size.width.into(), size.height.into())
    }

    #[test]
    fn a_large_picture_is_shrunk_to_fit_a_tile_in_its_own_shape() {
        for ((width, height), expected) in [
            ((1024, 1024), (260, 260)),
            ((2000, 1000), (340, 170)),
            ((600, 1200), (130, 260)),
            // Small ones stay whole.
            ((512, 512), (512, 512)),
            ((8, 4), (8, 4)),
        ] {
            let picture = read(png(width, height), Some(TILE_SIZE)).expect("decoded");
            assert_eq!(size(&picture.image, 0), expected, "{width}x{height}");
        }
        let whole = read(png(1024, 1024), None).expect("decoded");
        assert_eq!(size(&whole.image, 0), (1024, 1024));
    }

    #[test]
    fn the_size_of_the_file_is_kept_beside_its_small_picture() {
        let file = Size {
            width: px(2000.),
            height: px(1000.),
        };
        let small = read(png(2000, 1000), Some(TILE_SIZE)).expect("decoded");
        assert_eq!(size(&small.image, 0), (340, 170));
        assert_eq!(small.size, file);
        let whole = read(png(2000, 1000), None).expect("decoded");
        assert_eq!(size(&whole.image, 0), (2000, 1000));
        assert_eq!(whole.size, file);
    }

    #[test]
    fn a_picture_is_read_as_bgra_with_its_alpha() {
        // One left whole, one shrunk.
        for side in [8, 1024] {
            let picture = read(png(side, side), Some(TILE_SIZE)).expect("decoded");
            let (pixels, _) = picture.image.as_bytes(0).expect("frame").as_chunks::<4>();
            assert!(
                pixels.iter().all(|&pixel| pixel == [50, 100, 200, 128]),
                "{side}"
            );
        }
    }

    #[test]
    fn every_frame_of_an_animation_is_shrunk_and_keeps_its_delay() {
        let delay = Delay::from_numer_denom_ms(70, 1);
        let shades = [10, 20, 30];
        let frames: Vec<Frame> = shades
            .iter()
            .map(|&shade| {
                let pixels = RgbaImage::from_pixel(1024, 512, Rgba([shade, shade, shade, 255]));
                Frame::from_parts(pixels, 0, 0, delay)
            })
            .collect();
        let image = shrink(Arc::new(RenderImage::new(frames)), TILE_SIZE);
        assert_eq!(image.frame_count(), 3);
        for (index, shade) in shades.into_iter().enumerate() {
            assert_eq!(size(&image, index), (340, 170));
            assert_eq!(image.delay(index), delay);
            assert_eq!(image.as_bytes(index).expect("frame")[0], shade);
        }
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let mut truncated = png(64, 64);
        truncated.truncate(truncated.len() / 2);
        for bytes in [b"not a picture".to_vec(), truncated] {
            assert!(read(bytes, Some(TILE_SIZE)).is_err());
        }
    }
}
