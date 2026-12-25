//! Code every page uses: theme, translations and components.

use gpui_kit::App;

pub mod backend;
pub mod callbacks;
pub mod format;
pub mod i18n;
pub mod local_time;
pub mod stores;
pub mod theme;
pub mod ui;

/// Installs the globals the shared code needs. Runs after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    theme::init(cx);
    ui::init(cx);
}
