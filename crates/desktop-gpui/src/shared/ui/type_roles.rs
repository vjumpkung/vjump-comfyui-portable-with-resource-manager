//! The type roles of `globals.css`. GPUI has no letter spacing, so the design's
//! tracking on page titles and tags is not applied.

use gpui_kit::{FontWeight, SharedString, Styled, px, relative};

pub trait TypeRoles: Styled + Sized {
    /// `type-page-title`: 30px bold.
    fn type_page_title(self) -> Self {
        self.text_size(px(30.))
            .line_height(relative(1.25))
            .font_weight(FontWeight::BOLD)
    }

    /// `type-label`: 13px medium.
    fn type_label(self) -> Self {
        self.text_size(px(13.))
            .line_height(relative(1.5))
            .font_weight(FontWeight::MEDIUM)
    }

    /// `type-tag`: 12px semibold. Pass the text through [`tag_text`].
    fn type_tag(self) -> Self {
        self.text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
    }
}

impl<T: Styled> TypeRoles for T {}

/// The uppercase form `type-tag` displays; Thai has no case and stays as it is.
pub fn tag_text(text: &str) -> SharedString {
    text.to_uppercase().into()
}
