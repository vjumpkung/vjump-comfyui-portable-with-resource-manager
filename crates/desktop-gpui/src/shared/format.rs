//! `display.ts`: values as the pages print them.

use gpui_kit::{App, SharedString};

use super::i18n::t;

/// A size in GiB, or the word for an unknown value.
pub fn bytes(cx: &App, value: Option<f64>) -> SharedString {
    match value {
        Some(value) => gibibytes(value).into(),
        None => t(cx, "common.unknownValue"),
    }
}

fn gibibytes(value: f64) -> String {
    format!("{:.1} GiB", value / (1024. * 1024. * 1024.))
}

/// A wire value such as `custom_venv` as words.
pub fn label(value: &str) -> SharedString {
    value.replace('_', " ").into()
}

/// `overflow-wrap: anywhere`: lets a path or a hash wrap after any ASCII character, where
/// GPUI would otherwise break a Windows path after its drive letter.
pub fn wrap_anywhere(text: &str) -> String {
    let mut output = String::with_capacity(text.len() * 4);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        output.push(c);
        if c.is_ascii() && chars.peek().is_some_and(char::is_ascii) {
            output.push('\u{200B}')
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_and_wire_values() {
        assert_eq!(gibibytes(1024. * 1024. * 1024. * 1.5), "1.5 GiB");
        assert_eq!(label("custom_venv_path").as_ref(), "custom venv path");
    }
}
