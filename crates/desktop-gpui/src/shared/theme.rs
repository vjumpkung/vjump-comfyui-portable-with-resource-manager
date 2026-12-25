//! The design tokens of `ui/src/app/globals.css`, mapped onto GPUI Component's theme.
//!
//! Components read [`Palette`] through [`PaletteExt::palette`]. Built-in GPUI Component
//! controls read the mapped [`Theme`], where `accent` is the neutral hover wash
//! (`--muted`), not the pink brand accent.

use std::borrow::Cow;

use gpui_kit::component::{Theme, ThemeMode, scroll::ScrollbarMode};
use gpui_kit::{
    Anchor, App, BoxShadow, Div, FontWeight, Global, Hsla, InteractiveElement as _, Pixels, Styled,
    Window, WindowAppearance, div, point, px, relative, rgb, transparent_black,
};

/// Plus Jakarta Sans merged with Kanit's Thai glyphs.
pub const SANS_FONT: &str = "VJump Sans";
/// Geist Mono merged with Kanit's Thai glyphs.
pub const MONO_FONT: &str = "VJump Mono";

pub const RADIUS_XS: Pixels = px(4.);
pub const RADIUS_SM: Pixels = px(6.);
pub const RADIUS_MD: Pixels = px(8.);
pub const RADIUS_LG: Pixels = px(10.);
pub const RADIUS_XL: Pixels = px(14.);
pub const RADIUS_2XL: Pixels = px(18.);
pub const RADIUS_3XL: Pixels = px(22.);
pub const RADIUS_4XL: Pixels = px(26.);
/// Pills: GPUI clamps a radius to half the shorter side.
pub const RADIUS_FULL: Pixels = px(9999.);

/// Every colour token of the design, resolved for one appearance.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Palette {
    pub background: Hsla,
    pub foreground: Hsla,
    pub card: Hsla,
    pub card_foreground: Hsla,
    pub popover: Hsla,
    pub popover_foreground: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub secondary: Hsla,
    pub secondary_foreground: Hsla,
    pub muted: Hsla,
    pub muted_foreground: Hsla,
    pub accent: Hsla,
    pub accent_foreground: Hsla,
    pub destructive: Hsla,
    pub destructive_foreground: Hsla,
    /// `color-mix(in oklab, destructive 70%, foreground)`, for destructive text.
    pub destructive_ink: Hsla,
    /// `color-mix(in oklab, destructive 88%, foreground)`, the destructive hover fill.
    pub destructive_hover: Hsla,
    pub border: Hsla,
    pub input: Hsla,
    pub ring: Hsla,
    pub ink: Hsla,
    pub pink_ink: Hsla,
    /// Informational notes: pink mixed into the card (light) or background (dark).
    pub note_bg: Hsla,
    pub code_bg: Hsla,
    pub code_fg: Hsla,
    /// The edge of filled controls; transparent in dark mode.
    pub fill_edge: Hsla,
    pub brand_yellow: Hsla,
    pub brand_cyan: Hsla,
    pub brand_pink: Hsla,
    pub chart: [Hsla; 5],
    pub sidebar: Hsla,
    pub sidebar_foreground: Hsla,
    pub sidebar_primary: Hsla,
    pub sidebar_primary_foreground: Hsla,
    pub sidebar_accent: Hsla,
    pub sidebar_accent_foreground: Hsla,
    pub sidebar_border: Hsla,
    pub sidebar_ring: Hsla,
    /// Terminal palette of the log views; the log surface is dark in both appearances.
    pub log: LogPalette,
}

/// Colours of the log views.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct LogPalette {
    pub foreground: Hsla,
    pub red: Hsla,
    pub yellow: Hsla,
    pub green: Hsla,
    pub cyan: Hsla,
    pub caret: Hsla,
    pub selection: Hsla,
}

fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

fn log_palette() -> LogPalette {
    LogPalette {
        foreground: hex(0xe0e5ec),
        red: hex(0xff9e9e),
        yellow: hex(0xfff89c),
        green: hex(0xa8f3b7),
        cyan: hex(0x9ffaff),
        caret: hex(0xff9fed),
        selection: hex(0xff9fed).opacity(0.33),
    }
}

impl Palette {
    pub fn light() -> Self {
        Self {
            background: hex(0xe0e5ec),
            foreground: hex(0x2a313a),
            card: hex(0xedf1f5),
            card_foreground: hex(0x2a313a),
            popover: hex(0xf4f6f9),
            popover_foreground: hex(0x2a313a),
            primary: hex(0xfff89c),
            primary_foreground: hex(0x2a313a),
            secondary: hex(0x9ffaff),
            secondary_foreground: hex(0x2a313a),
            muted: hex(0xd2d8e0),
            muted_foreground: hex(0x4b5562),
            accent: hex(0xff9fed),
            accent_foreground: hex(0x2a313a),
            // oklch(0.577 0.245 27.325)
            destructive: hex(0xe7000b),
            destructive_foreground: hex(0xffffff),
            destructive_ink: hex(0xad302b),
            destructive_hover: hex(0xd0201e),
            border: hex(0xb6bfc9),
            input: hex(0x6f7a87),
            ring: hex(0xa3237e),
            ink: hex(0x2a313a),
            pink_ink: hex(0xa3237e),
            note_bg: hex(0xf1dff3),
            code_bg: hex(0x2a313a),
            code_fg: hex(0xe0e5ec),
            fill_edge: hex(0x2a313a),
            brand_yellow: hex(0xfff89c),
            brand_cyan: hex(0x9ffaff),
            brand_pink: hex(0xff9fed),
            chart: [
                hex(0xfff89c),
                hex(0x9ffaff),
                hex(0xff9fed),
                hex(0x4b5562),
                hex(0x2a313a),
            ],
            sidebar: hex(0xedf1f5),
            sidebar_foreground: hex(0x2a313a),
            sidebar_primary: hex(0xfff89c),
            sidebar_primary_foreground: hex(0x2a313a),
            sidebar_accent: hex(0xff9fed),
            sidebar_accent_foreground: hex(0x2a313a),
            sidebar_border: hex(0xb6bfc9),
            sidebar_ring: hex(0xa3237e),
            log: log_palette(),
        }
    }

    pub fn dark() -> Self {
        Self {
            background: hex(0x2a313a),
            foreground: hex(0xe0e5ec),
            card: hex(0x343d48),
            card_foreground: hex(0xe0e5ec),
            popover: hex(0x343d48),
            popover_foreground: hex(0xe0e5ec),
            primary: hex(0xfff89c),
            primary_foreground: hex(0x2a313a),
            secondary: hex(0x9ffaff),
            secondary_foreground: hex(0x2a313a),
            muted: hex(0x3b4652),
            muted_foreground: hex(0xb8c0c9),
            accent: hex(0xff9fed),
            accent_foreground: hex(0x2a313a),
            // oklch(0.704 0.191 22.216)
            destructive: hex(0xff6467),
            destructive_foreground: hex(0x2a313a),
            destructive_ink: hex(0xfc908f),
            destructive_hover: hex(0xfe7777),
            border: hex(0x4a5563),
            input: hex(0x808d9c),
            ring: hex(0xff9fed),
            ink: hex(0x2a313a),
            pink_ink: hex(0xff9fed),
            note_bg: hex(0x443e4f),
            code_bg: hex(0x1f252c),
            code_fg: hex(0xe0e5ec),
            fill_edge: transparent_black(),
            brand_yellow: hex(0xfff89c),
            brand_cyan: hex(0x9ffaff),
            brand_pink: hex(0xff9fed),
            chart: [
                hex(0xfff89c),
                hex(0x9ffaff),
                hex(0xff9fed),
                hex(0xb8c0c9),
                hex(0xe0e5ec),
            ],
            sidebar: hex(0x343d48),
            sidebar_foreground: hex(0xe0e5ec),
            sidebar_primary: hex(0xfff89c),
            sidebar_primary_foreground: hex(0x2a313a),
            sidebar_accent: hex(0xff9fed),
            sidebar_accent_foreground: hex(0x2a313a),
            sidebar_border: hex(0x4a5563),
            sidebar_ring: hex(0xff9fed),
            log: log_palette(),
        }
    }
}

/// The theme stored in the backend settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeSetting {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeSetting {
    /// Reads the settings value `system`, `light` or `dark`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Whether the dark palette applies, given what the system prefers.
    pub fn is_dark(self, prefers_dark: bool) -> bool {
        match self {
            Self::System => prefers_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

struct ActiveTheme {
    setting: ThemeSetting,
    dark: bool,
    palette: Palette,
}

impl Global for ActiveTheme {}

/// Reads the current tokens.
pub trait PaletteExt {
    fn palette(&self) -> &Palette;
}

impl PaletteExt for App {
    fn palette(&self) -> &Palette {
        &self.global::<ActiveTheme>().palette
    }
}

/// Registers the fonts and follows the system appearance.
pub(super) fn init(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/VJumpSans-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/VJumpSans-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/VJumpSans-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/VJumpSans-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/VJumpMono-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../assets/fonts/VJumpMono-Medium.ttf")),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("could not register the application fonts: {error}");
    }
    set_theme(ThemeSetting::System, cx);
}

/// Applies the settings theme to every window.
pub fn set_theme(setting: ThemeSetting, cx: &mut App) {
    let prefers_dark = matches!(
        cx.window_appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    apply(setting, setting.is_dark(prefers_dark), cx);
}

/// The settings theme last passed to [`set_theme`].
pub fn theme_setting(cx: &App) -> ThemeSetting {
    cx.global::<ActiveTheme>().setting
}

/// Whether the dark palette is showing.
pub fn is_dark(cx: &App) -> bool {
    cx.global::<ActiveTheme>().dark
}

/// Re-resolves [`ThemeSetting::System`] when `window` changes appearance.
pub fn follow_system(window: &mut Window) {
    window
        .observe_window_appearance(|_, cx| {
            if theme_setting(cx) == ThemeSetting::System {
                set_theme(ThemeSetting::System, cx);
            }
        })
        .detach();
}

fn apply(setting: ThemeSetting, dark: bool, cx: &mut App) {
    let palette = if dark {
        Palette::dark()
    } else {
        Palette::light()
    };
    cx.set_global(ActiveTheme {
        setting,
        dark,
        palette,
    });
    // Switching the mode loads GPUI Component's own theme file, so the design
    // tokens go in with a second update.
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    Theme::update(cx, |theme| map(theme, &palette, dark));
}

fn map(theme: &mut Theme, p: &Palette, dark: bool) {
    theme.font_family = SANS_FONT.into();
    theme.mono_font_family = MONO_FONT.into();
    theme.font_size = px(16.);
    theme.mono_font_size = px(12.);
    theme.radius = RADIUS_MD;
    theme.radius_lg = RADIUS_XL;
    theme.shadow = false;
    // The components draw the design's 2px ring at a 2px offset themselves.
    theme.focus_ring = false;
    theme.scrollbar_mode = ScrollbarMode::Scrolling;
    theme.notification.placement = Anchor::BottomRight;
    theme.notification.width = px(356.);
    theme.notification.margins.right = px(16.);
    theme.notification.margins.bottom = px(16.);

    let c = &mut theme.colors;
    c.background = p.background;
    c.foreground = p.foreground;
    c.border = p.border;
    c.input = p.input;
    c.ring = p.ring;
    c.caret = p.ring;
    // GPUI keeps the text colour under a selection, so dark mode needs a lighter wash.
    c.selection = if dark {
        p.accent.opacity(0.4)
    } else {
        p.accent
    };
    c.popover = p.popover;
    c.popover_foreground = p.popover_foreground;
    c.group_box = p.card;
    c.group_box_foreground = p.card_foreground;
    c.primary = p.primary;
    c.primary_foreground = p.primary_foreground;
    c.primary_hover = p.primary.opacity(0.85);
    c.primary_active = p.primary.opacity(0.85);
    // In GPUI Component `secondary` and `accent` are neutral surfaces: its
    // ghost buttons (dialog and toast close among them) draw their glyph in
    // `secondary_foreground`. The design's cyan and pink would be wrong there,
    // so they stay in the palette and in the explicit button and table colours.
    c.secondary = p.muted;
    c.secondary_foreground = p.foreground;
    c.secondary_hover = p.muted;
    c.secondary_active = p.muted;
    c.muted = p.muted;
    c.muted_foreground = p.muted_foreground;
    c.accent = p.muted;
    c.accent_foreground = p.foreground;

    c.button = p.card;
    c.button_foreground = p.foreground;
    c.button_hover = p.muted;
    c.button_active = p.muted;
    c.button_primary = p.primary;
    c.button_primary_foreground = p.primary_foreground;
    c.button_primary_hover = c.primary_hover;
    c.button_primary_active = c.primary_active;
    c.button_secondary = p.secondary;
    c.button_secondary_foreground = p.secondary_foreground;
    c.button_secondary_hover = p.secondary.opacity(0.85);
    c.button_secondary_active = p.secondary.opacity(0.85);
    c.button_danger = p.destructive;
    c.button_danger_foreground = p.destructive_foreground;
    c.button_danger_hover = p.destructive_hover;
    c.button_danger_active = p.destructive_hover;

    c.danger = p.destructive;
    c.danger_foreground = p.destructive_foreground;
    c.danger_hover = p.destructive_hover;
    c.danger_active = p.destructive_hover;
    // The design's status icons are monochrome.
    c.success = p.foreground;
    c.success_foreground = p.background;
    c.info = p.foreground;
    c.info_foreground = p.background;
    c.warning = p.foreground;
    c.warning_foreground = p.background;

    c.link = p.foreground;
    c.link_hover = p.foreground;
    c.link_active = p.foreground;

    c.list = p.card;
    c.list_hover = p.muted;
    c.list_active = p.muted;
    c.list_active_border = p.ring;
    c.list_even = p.muted.opacity(0.5);
    c.list_head = p.secondary;
    c.table = p.card;
    c.table_head = p.secondary;
    c.table_head_foreground = p.secondary_foreground;
    c.table_even = p.muted.opacity(0.5);
    c.table_hover = p.muted;
    c.table_active = p.muted;
    c.table_active_border = p.ring;
    c.table_row_border = p.border;

    c.scrollbar = transparent_black();
    c.scrollbar_thumb = p.input;
    c.scrollbar_thumb_hover = p.input;
    c.skeleton = p.muted;
    c.progress_bar = p.secondary;
    c.overlay = p.ink.opacity(0.7);
    c.drag_border = p.ring;
    c.drop_target = p.secondary.opacity(0.3);
    c.window_border = p.border;

    c.sidebar = p.sidebar;
    c.sidebar_foreground = p.sidebar_foreground;
    c.sidebar_primary = p.sidebar_primary;
    c.sidebar_primary_foreground = p.sidebar_primary_foreground;
    c.sidebar_accent = p.sidebar_accent;
    c.sidebar_accent_foreground = p.sidebar_accent_foreground;
    c.sidebar_border = p.sidebar_border;

    [c.chart_1, c.chart_2, c.chart_3, c.chart_4, c.chart_5] = p.chart;
}

/// The page surface: the body colours, font and line height of the design.
pub fn body(cx: &App) -> Div {
    let p = cx.palette();
    div()
        .size_full()
        .bg(p.background)
        .text_color(p.foreground)
        .font_family(SANS_FONT)
        .font_weight(FontWeight::NORMAL)
        .line_height(relative(1.5))
}

/// The 2px ring at a 2px offset that marks keyboard focus.
///
/// Add it as a child of a `relative()` element whose border is `border` wide and
/// whose corners have `radius`.
pub fn focus_ring(radius: Pixels, border: Pixels, cx: &App) -> Div {
    // Absolute insets start inside the border.
    let inset = -(px(4.) + border);
    let radius = radius + px(4.);
    div()
        .absolute()
        .top(inset)
        .left(inset)
        .right(inset)
        .bottom(inset)
        .border_2()
        .border_color(cx.palette().ring)
        .rounded(radius)
        .debug_selector(|| "focus-ring".into())
}

/// Tailwind's `shadow-2xl`, used by popups.
pub fn overlay_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: gpui_kit::black().opacity(0.25),
        offset: point(px(0.), px(25.)),
        blur_radius: px(50.),
        spread_radius: px(-12.),
        inset: false,
    }]
}

#[cfg(test)]
mod tests {
    use super::ThemeSetting;

    #[test]
    fn a_setting_resolves_against_the_system_preference() {
        for (value, prefers_dark, dark) in [
            ("system", false, false),
            ("system", true, true),
            ("light", true, false),
            ("dark", false, true),
        ] {
            let setting = ThemeSetting::parse(value).expect("known setting");
            assert_eq!(setting.as_str(), value);
            assert_eq!(setting.is_dark(prefers_dark), dark);
        }
        assert_eq!(ThemeSetting::parse("Dark"), None);
    }
}
