//! `model-list.ts`: filtering, ordering and the values as the library prints them.

use std::{cmp::Ordering, collections::BTreeSet};

use gpui_kit::{App, SharedString};
use presentation::ipc::library_dto::{ModelEntryDto, ModelLocationDto};

use crate::shared::{i18n::t, local_time::date_time};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SortKey {
    #[default]
    Name,
    Category,
    Size,
    Modified,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Filters {
    pub search: String,
    /// Empty for every category.
    pub category: String,
    /// Empty for every root.
    pub root: String,
    pub sort: SortKey,
    pub descending: bool,
}

/// A stable identity that survives refetches, scrolling and filtering.
pub(super) fn key(location: &ModelLocationDto) -> String {
    format!("{}:{}", location.root_id, location.path)
}

/// Punctuation in collation order; it comes before digits, and digits before letters.
const PUNCTUATION: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

/// The characters in the order `localeCompare` reads them: a Thai leading vowel
/// sorts after the consonant it is written before.
fn collation(text: &str) -> Vec<(u8, u32, char)> {
    let mut chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i + 1 < chars.len() {
        if ('\u{e40}'..='\u{e44}').contains(&chars[i]) {
            chars.swap(i, i + 1);
            i += 1;
        }
        i += 1;
    }
    chars
        .into_iter()
        .map(|c| {
            let lower = c.to_lowercase().next().unwrap_or(c);
            if c.is_whitespace() {
                (0, u32::from(c), c)
            } else if let Some(position) = PUNCTUATION.find(c) {
                (1, position as u32, c)
            } else if c.is_ascii_digit() {
                (2, u32::from(c), c)
            } else {
                (3, u32::from(lower), c)
            }
        })
        .collect()
}

/// Like `localeCompare`: case only breaks ties, and with `numeric` digit runs
/// compare as numbers.
fn compare_text(a: &str, b: &str, numeric: bool) -> Ordering {
    /// The digit run at `at` without leading zeros, moving `at` past it.
    fn digits(text: &[(u8, u32, char)], at: &mut usize) -> Vec<char> {
        let run = text[*at..].iter().take_while(|c| c.0 == 2).count();
        let value = text[*at..*at + run]
            .iter()
            .map(|c| c.2)
            .skip_while(|c| *c == '0')
            .collect();
        *at += run;
        value
    }
    let (left, right) = (collation(a), collation(b));
    let (mut i, mut j) = (0, 0);
    while i < left.len() && j < right.len() {
        let (x, y) = (left[i], right[j]);
        let order = if numeric && x.0 == 2 && y.0 == 2 {
            let (x, y) = (digits(&left, &mut i), digits(&right, &mut j));
            x.len().cmp(&y.len()).then_with(|| x.cmp(&y))
        } else {
            i += 1;
            j += 1;
            (x.0, x.1).cmp(&(y.0, y.1))
        };
        if order.is_ne() {
            return order;
        }
    }
    (i < left.len())
        .cmp(&(j < right.len()))
        .then_with(|| b.cmp(a))
}

/// The positions of the shown models, in order.
pub(super) fn filter_models(models: &[ModelEntryDto], filters: &Filters) -> Vec<usize> {
    let needle = filters.search.trim().to_lowercase();
    let mut shown: Vec<usize> = (0..models.len())
        .filter(|&i| {
            let model = &models[i];
            (filters.category.is_empty() || model.category == filters.category)
                && (filters.root.is_empty() || model.location.root_id == filters.root)
                && (needle.is_empty()
                    || [&model.name, &model.subfolder, &model.category]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&needle)))
        })
        .collect();
    shown.sort_by(|&a, &b| {
        let (a, b) = (&models[a], &models[b]);
        let order = match filters.sort {
            SortKey::Name => compare_text(&a.name, &b.name, true),
            SortKey::Category => compare_text(&a.category, &b.category, false)
                .then_with(|| compare_text(&a.name, &b.name, false)),
            SortKey::Size => a.size.total_cmp(&b.size),
            SortKey::Modified => a.modified_ms.total_cmp(&b.modified_ms),
        };
        if filters.descending {
            order.reverse()
        } else {
            order
        }
    });
    shown
}

pub(super) fn categories_of(models: &[ModelEntryDto]) -> Vec<String> {
    let mut categories: Vec<String> = models
        .iter()
        .map(|model| model.category.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    categories.sort_by(|a, b| compare_text(a, b, false));
    categories
}

/// Where an arrow or paging key moves to.
pub(super) fn destination(key: &str, current: usize, len: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(
        match key {
            "down" => current.saturating_add(1),
            "up" => current.saturating_sub(1),
            "pagedown" => current.saturating_add(10),
            "pageup" => current.saturating_sub(10),
            "home" => 0,
            "end" => last,
            _ => return None,
        }
        .min(last),
    )
}

/// The extension including its dot, or nothing (mirrors the backend rule).
pub(super) fn extension(name: &str) -> &str {
    name.rfind('.')
        .filter(|i| *i > 0)
        .map_or("", |i| &name[i..])
}

/// `formatBytes`: binary units, one decimal above bytes.
pub(super) fn size(mut n: f64) -> String {
    if !n.is_finite() || n < 0. {
        return "0 B".into();
    }
    let mut i = 0;
    while n >= 1024. && i < 4 {
        n /= 1024.;
        i += 1
    }
    if i == 0 {
        format!("{n:.0} B")
    } else {
        format!("{n:.1} {}", ["B", "KiB", "MiB", "GiB", "TiB"][i])
    }
}

pub(super) fn source_label(cx: &App, model: &ModelEntryDto) -> SharedString {
    if let Some(version) = model.civitai_version_id {
        format!("CivitAI v{version}").into()
    } else if model.source_job_id.is_some() {
        t(cx, "library.source.downloaded")
    } else {
        t(cx, "library.source.local")
    }
}

/// The date in the user's own time zone and format, or the word for none.
pub(super) fn formatted_modified(cx: &App, ms: f64) -> SharedString {
    let date = date_time(ms);
    date.map_or_else(|| t(cx, "common.unknownValue"), Into::into)
}

/// `Recycle Bin` on Windows, `Trash` elsewhere.
pub(super) fn trash_name(cx: &App) -> SharedString {
    if cfg!(windows) {
        t(cx, "library.recycleBin")
    } else {
        t(cx, "library.trash")
    }
}
