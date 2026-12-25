//! The components of `ui/src/shared/ui`, with the same variants, sizes and
//! dimensions.

use gpui_kit::App;

mod alert;
mod badge;
mod button;
mod card;
pub mod dialogs;
mod empty_state;
mod error_message;
mod error_notice;
mod field;
mod form;
mod icons;
mod input;
mod loading_screen;
mod log_view;
mod options_select;
mod progress;
mod scroll_area;
mod skeleton;
mod smooth_wheel;
mod status_badge;
mod table;
pub mod toast;
mod toggle;
mod tooltip;
mod type_roles;
mod visible_rows;

pub use alert::{Alert, AlertVariant};
pub use badge::{Badge, BadgeVariant};
pub use button::{Button, ButtonSize, ButtonVariant};
pub use card::Card;
pub use empty_state::EmptyState;
pub use error_message::error_message;
pub use error_notice::ErrorNotice;
pub use field::{Field, FieldGroup, FieldSet, label};
pub use form::{Checkbox, Radio, RadioGroup};
pub use icons::{AppAssets, Lucide, icon, sized_icon};
pub use input::{InputEvent, InputState, TextInput};
pub use loading_screen::LoadingScreen;
pub use log_view::{LogView, plain_log, plain_stream};
pub use options_select::{OptionsSelect, SelectOption, SelectSize};
pub use progress::Progress;
pub use scroll_area::ScrollY;
pub use skeleton::{separator, skeleton, spinner};
pub use smooth_wheel::SmoothWheel;
pub use status_badge::StatusBadge;
pub use table::{Column, INNER_RADIUS, Table, TableHeader, TableRow, table_frame};
pub use toggle::{Toggle, ToggleGroup, ToggleSize, ToggleVariant};
pub use tooltip::tooltip;
pub use type_roles::{TypeRoles, tag_text};
pub use visible_rows::visible_rows;

/// Binds the keys the shared components handle themselves.
pub(super) fn init(cx: &mut App) {
    options_select::init(cx);
}
