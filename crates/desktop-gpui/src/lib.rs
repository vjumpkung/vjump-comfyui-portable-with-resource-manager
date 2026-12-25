//! GPUI edition of the vjumpkung ComfyUI manager.

use gpui_kit::App;

pub mod app;
pub mod features;
pub mod host;
pub mod shared;
mod viewer;

pub use shared::ui::AppAssets;

/// Initialises GPUI Kit, the fonts, the theme and the shared components.
///
/// Call once, before opening a window, in an application started with
/// [`AppAssets`].
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    shared::init(cx);
}
