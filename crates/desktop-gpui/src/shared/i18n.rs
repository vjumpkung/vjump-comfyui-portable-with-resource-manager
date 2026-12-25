//! English and Thai strings, shared with the web UI through
//! `ui/src/shared/i18n/translations.json`.
//!
//! GPUI wraps lines without a dictionary, so Thai would break at spaces only. The Thai
//! strings therefore carry a zero width space at every word boundary; strip them with
//! [`without_breaks`] before handing a string to anything but the screen.

use std::{collections::HashMap, sync::LazyLock};

use gpui_kit::{App, Global, SharedString};
use icu_segmenter::{LineSegmenter, options::LineBreakOptions};

const BREAK: char = '\u{200B}';

const TRANSLATIONS: &str = include_str!("../../../../ui/src/shared/i18n/translations.json");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    En,
    Th,
}

/// The supported languages with their endonyms.
pub const LANGUAGES: [(Language, &str); 2] = [(Language::En, "English"), (Language::Th, "ไทย")];

impl Language {
    /// The settings value, `en` or `th`.
    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Th => "th",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        LANGUAGES
            .iter()
            .map(|(language, _)| *language)
            .find(|language| language.code() == code)
    }
}

/// A value put into a `{name}` placeholder.
///
/// A number named `count` also picks the plural form.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Text(SharedString),
}

macro_rules! number_values {
    ($($type:ty),*) => {$(
        impl From<$type> for Value {
            fn from(value: $type) -> Self {
                Self::Number(value as f64)
            }
        }
    )*};
}

number_values!(i32, i64, u16, u32, u64, usize, f64);

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string().into())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::Text(value.into())
    }
}

impl From<SharedString> for Value {
    fn from(value: SharedString) -> Self {
        Self::Text(value)
    }
}

impl From<&SharedString> for Value {
    fn from(value: &SharedString) -> Self {
        Self::Text(value.clone())
    }
}

impl From<&String> for Value {
    fn from(value: &String) -> Self {
        Self::Text(value.clone().into())
    }
}

type Catalog = HashMap<String, String>;

struct Catalogs {
    en: Catalog,
    th: Catalog,
}

impl Catalogs {
    fn parse(json: &str) -> Result<Self, serde_json::Error> {
        let mut all: HashMap<String, Catalog> = serde_json::from_str(json)?;
        let mut th = all.remove("th").unwrap_or_default();
        for value in th.values_mut() {
            *value = break_thai(value);
        }
        Ok(Self {
            en: all.remove("en").unwrap_or_default(),
            th,
        })
    }

    fn lookup(&self, language: Language, key: &str, values: &[(&str, Value)]) -> Option<&str> {
        let catalog = match language {
            Language::En => &self.en,
            Language::Th => &self.th,
        };
        let count = values.iter().find_map(|(name, value)| match value {
            Value::Number(count) if *name == "count" => Some(*count),
            _ => None,
        });
        let text = |key: &str| catalog.get(key).map(String::as_str);
        match count {
            Some(count) => {
                // CLDR: English is `one` only for exactly 1; Thai has no `one`.
                let one = language == Language::En && count == 1.0;
                let suffix = if one { "one" } else { "other" };
                text(&format!("{key}_{suffix}"))
                    .or_else(|| text(&format!("{key}_other")))
                    .or_else(|| text(key))
            }
            None => text(key),
        }
    }

    fn translate(&self, language: Language, key: &str, values: &[(&str, Value)]) -> String {
        let message = self
            .lookup(language, key, values)
            .or_else(|| self.lookup(Language::En, key, values))
            .unwrap_or(key);
        interpolate(message, values)
    }
}

fn is_thai(c: char) -> bool {
    ('\u{0E00}'..='\u{0E7F}').contains(&c)
}

/// Marks the word boundaries inside Thai text. Other scripts, and so the `{name}`
/// placeholders, are left alone: GPUI already breaks them.
fn break_thai(text: &str) -> String {
    if !text.chars().any(is_thai) {
        return text.to_owned();
    }
    let segmenter = LineSegmenter::new_dictionary(LineBreakOptions::default());
    let mut output = String::with_capacity(text.len() * 2);
    let mut copied = 0;
    for at in segmenter.segment_str(text) {
        let inside_thai = text[..at].chars().next_back().is_some_and(is_thai)
            && text[at..].chars().next().is_some_and(is_thai);
        if inside_thai {
            output.push_str(&text[copied..at]);
            output.push(BREAK);
            copied = at;
        }
    }
    output.push_str(&text[copied..]);
    output
}

/// A translated string without its word boundary marks, for accessible names and
/// copied text.
pub fn without_breaks(text: &str) -> String {
    text.replace(BREAK, "")
}

/// Replaces `{name}` with its value and leaves unknown placeholders as they are.
fn interpolate(message: &str, values: &[(&str, Value)]) -> String {
    let mut output = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(open) = rest.find('{') {
        output.push_str(&rest[..open]);
        rest = &rest[open..];
        // A placeholder is a brace pair around at least one non-brace character.
        let name = rest[1..]
            .find(['{', '}'])
            .filter(|end| *end > 0 && rest.as_bytes()[end + 1] == b'}')
            .map(|end| &rest[1..end + 1]);
        let Some(name) = name else {
            output.push('{');
            rest = &rest[1..];
            continue;
        };
        match values.iter().find(|(key, _)| *key == name) {
            Some((_, Value::Text(text))) => output.push_str(text),
            Some((_, Value::Number(number))) => output.push_str(&number.to_string()),
            None => output.push_str(&rest[..name.len() + 2]),
        }
        rest = &rest[name.len() + 2..];
    }
    output.push_str(rest);
    output
}

static CATALOGS: LazyLock<Catalogs> = LazyLock::new(|| {
    Catalogs::parse(TRANSLATIONS).expect("translations.json is checked by the i18n tests")
});

/// Translates outside the application context.
pub fn translate(language: Language, key: &str, values: &[(&str, Value)]) -> String {
    CATALOGS.translate(language, key, values)
}

struct CurrentLanguage(Language);

impl Global for CurrentLanguage {}

/// The language [`t`] translates into.
pub fn language(cx: &App) -> Language {
    cx.try_global::<CurrentLanguage>()
        .map_or_else(Language::default, |current| current.0)
}

/// Switches the language and redraws every window.
pub fn set_language(language: Language, cx: &mut App) {
    cx.set_global(CurrentLanguage(language));
    cx.refresh_windows();
}

/// The string for `key` in the current language, else English, else the key.
pub fn t(cx: &App, key: &'static str) -> SharedString {
    tf(cx, key, &[])
}

/// [`t`] with `{name}` values; a numeric `count` picks `_one` or `_other`.
pub fn tf(cx: &App, key: &'static str, values: &[(&str, Value)]) -> SharedString {
    translate(language(cx), key, values).into()
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        fs,
        path::{Path, PathBuf},
    };

    use super::{CATALOGS, Catalogs, LANGUAGES, Language, TRANSLATIONS, Value, translate};

    fn fixtures() -> Catalogs {
        Catalogs::parse(TRANSLATIONS).expect("translations parse")
    }

    fn placeholders(message: &str) -> BTreeSet<&str> {
        message
            .split('{')
            .skip(1)
            .filter_map(|part| part.split_once('}').map(|(name, _)| name))
            .filter(|name| !name.is_empty())
            .collect()
    }

    fn count(count: impl Into<Value>) -> [(&'static str, Value); 1] {
        [("count", count.into())]
    }

    #[test]
    fn both_languages_define_the_same_keys_with_both_plural_forms() {
        let keys: BTreeSet<&String> = CATALOGS.en.keys().collect();
        assert!(keys.len() > 1000);
        assert_eq!(keys, CATALOGS.th.keys().collect());
        for key in &keys {
            if let Some(base) = key.strip_suffix("_one") {
                assert!(CATALOGS.en.contains_key(&format!("{base}_other")), "{key}");
            }
            if let Some(base) = key.strip_suffix("_other") {
                assert!(CATALOGS.en.contains_key(&format!("{base}_one")), "{key}");
            }
        }
    }

    #[test]
    fn no_value_is_empty_and_placeholders_match() {
        for (key, english) in &CATALOGS.en {
            let thai = &CATALOGS.th[key];
            assert!(!english.trim().is_empty(), "{key}");
            assert!(!thai.trim().is_empty(), "{key}");
            assert_eq!(placeholders(english), placeholders(thai), "{key}");
        }
    }

    #[test]
    fn translates_into_the_requested_language() {
        assert_eq!(translate(Language::En, "common.language", &[]), "Language");
        assert_eq!(translate(Language::Th, "common.language", &[]), "ภาษา");
    }

    #[test]
    fn thai_carries_a_break_at_every_word_boundary_and_nothing_else_changes() {
        let raw: std::collections::HashMap<String, super::Catalog> =
            serde_json::from_str(TRANSLATIONS).unwrap();
        for (key, thai) in &CATALOGS.th {
            assert_eq!(super::without_breaks(thai), raw["th"][key], "{key}");
            assert_eq!(placeholders(thai), placeholders(&raw["th"][key]), "{key}");
        }
        assert_eq!(CATALOGS.en, raw["en"]);
        // "Language setting": the marks fall between the words, never inside one.
        assert_eq!(
            super::break_thai("การตั้งค่าภาษา"),
            "การ\u{200B}ตั้ง\u{200B}ค่า\u{200B}ภาษา"
        );
        assert_eq!(super::break_thai("ComfyUI {name} 3"), "ComfyUI {name} 3");
    }

    #[test]
    fn interpolates_values_and_keeps_missing_placeholders() {
        let mut catalogs = fixtures();
        let template = "{name}: {count}; {missing}; {name}";
        catalogs
            .en
            .insert("common.language".into(), template.into());
        let values = [("name", "ComfyUI".into()), ("count", 0.into())];
        assert_eq!(
            catalogs.translate(Language::En, "common.language", &values),
            "ComfyUI: 0; {missing}; ComfyUI"
        );
        assert_eq!(
            catalogs.translate(Language::En, "common.language", &[]),
            template
        );
    }

    #[test]
    fn leaves_braces_that_are_not_placeholders() {
        let values = [("a", "1".into())];
        assert_eq!(
            super::interpolate("{} {{a}} {a {a}", &values),
            "{} {1} {a 1"
        );
        assert_eq!(super::interpolate("end {", &values), "end {");
    }

    #[test]
    fn selects_english_one_and_other() {
        let text = |n: Value| translate(Language::En, "common.itemCount", &count(n));
        assert_eq!(text(1.into()), "1 item");
        assert_eq!(text(0.into()), "0 items");
        assert_eq!(text(2.into()), "2 items");
        assert_eq!(text(1.5.into()), "1.5 items");
    }

    #[test]
    fn thai_always_uses_other() {
        let mut catalogs = fixtures();
        catalogs
            .th
            .insert("common.itemCount_one".into(), "unexpected one".into());
        for (n, expected) in [(0, "0 รายการ"), (1, "1 รายการ"), (2, "2 รายการ")]
        {
            assert_eq!(
                catalogs.translate(Language::Th, "common.itemCount", &count(n)),
                expected
            );
        }
    }

    #[test]
    fn falls_back_to_other_when_the_selected_form_is_missing() {
        let mut catalogs = fixtures();
        catalogs.en.remove("common.itemCount_one");
        assert_eq!(
            catalogs.translate(Language::En, "common.itemCount", &count(1)),
            "1 items"
        );
    }

    #[test]
    fn falls_back_to_english_with_english_plural_rules() {
        let mut catalogs = fixtures();
        for key in [
            "common.language",
            "common.itemCount_one",
            "common.itemCount_other",
        ] {
            catalogs.th.remove(key);
        }
        assert_eq!(
            catalogs.translate(Language::Th, "common.language", &[]),
            "Language"
        );
        assert_eq!(
            catalogs.translate(Language::Th, "common.itemCount", &count(1)),
            "1 item"
        );
        assert_eq!(
            catalogs.translate(Language::Th, "common.itemCount", &count(2)),
            "2 items"
        );
    }

    #[test]
    fn falls_back_to_the_key() {
        let mut catalogs = fixtures();
        catalogs.en.remove("common.language");
        catalogs.th.remove("common.language");
        assert_eq!(
            catalogs.translate(Language::Th, "common.language", &[]),
            "common.language"
        );
        // A plural key needs a numeric count.
        for values in [vec![], vec![("count", "1".into())]] {
            assert_eq!(
                catalogs.translate(Language::En, "common.itemCount", &values),
                "common.itemCount"
            );
        }
    }

    #[test]
    fn lists_the_languages_by_endonym() {
        assert_eq!(
            LANGUAGES,
            [(Language::En, "English"), (Language::Th, "ไทย")]
        );
        assert_eq!(Language::from_code("en"), Some(Language::En));
        assert_eq!(Language::from_code("th"), Some(Language::Th));
        for code in ["EN", "fr", ""] {
            assert_eq!(Language::from_code(code), None);
        }
    }

    fn rust_sources(directory: &Path, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(directory).expect("source directory") {
            let path = entry.expect("source entry").path();
            if path.is_dir() {
                rust_sources(&path, files);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }

    /// Keys reach `t` directly or through tables, so every string literal that
    /// starts with a catalog namespace counts. Tests use the `zz.` namespace for
    /// keys that must not exist.
    #[test]
    fn every_key_used_in_rust_exists_in_both_languages() {
        let namespaces: BTreeSet<&str> = CATALOGS
            .en
            .keys()
            .filter_map(|key| key.split_once('.').map(|(namespace, _)| namespace))
            .collect();
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        for directory in ["src", "examples"] {
            rust_sources(&manifest.join(directory), &mut files);
        }

        let mut used = BTreeSet::new();
        for file in files {
            let source = fs::read_to_string(&file).expect("read source");
            // Odd segments between quotes are literal contents, near enough:
            // a key never holds a quote or a backslash.
            for line in source.lines() {
                for literal in line.split('"').skip(1).step_by(2) {
                    let is_key = literal.split_once('.').is_some_and(|(namespace, rest)| {
                        namespaces.contains(namespace)
                            && !rest.is_empty()
                            && rest
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
                    });
                    let is_file = [".ico", ".json", ".rs", ".svg", ".ttf", ".txt", ".log"]
                        .iter()
                        .any(|extension| literal.ends_with(extension));
                    if is_key && !is_file {
                        used.insert(literal.to_string());
                    }
                }
            }
        }
        assert!(used.len() > 10, "the scan found only {used:?}");

        for catalog in [&CATALOGS.en, &CATALOGS.th] {
            let missing: Vec<&String> = used
                .iter()
                .filter(|key| {
                    !catalog.contains_key(*key) && !catalog.contains_key(&format!("{key}_other"))
                })
                .collect();
            assert!(missing.is_empty(), "missing keys: {missing:?}");
        }
    }
}
