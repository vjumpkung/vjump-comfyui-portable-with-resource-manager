//! `format.ts`: sizes, keys and paths as the gallery prints and sends them.

use presentation::ipc::gallery_dto::{
    GalleryAreaDto, GalleryEntryDto, GalleryEntryRefDto, GalleryLocationDto,
};

const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];

pub fn bytes(value: Option<f64>) -> String {
    let Some(mut scaled) = value.filter(|value| value.is_finite() && *value >= 0.) else {
        return "0 B".into();
    };
    let mut unit = 0;
    while scaled >= 1024. && unit < UNITS.len() - 1 {
        scaled /= 1024.;
        unit += 1;
    }
    let decimals = usize::from(unit > 0);
    format!("{scaled:.decimals$} {}", UNITS[unit])
}

/// A stable identity that survives refetches, scrolling and navigation.
pub fn key_of(location: &GalleryLocationDto) -> String {
    let area = match location.area {
        GalleryAreaDto::Input => "input",
        GalleryAreaDto::Output => "output",
    };
    format!("{area}:{}", location.path)
}

/// The references the backend needs to refuse an entry that changed since it was listed.
pub fn entry_refs(entries: &[GalleryEntryDto]) -> Vec<GalleryEntryRefDto> {
    entries
        .iter()
        .map(|entry| GalleryEntryRefDto {
            location: entry.location.clone(),
            revision: entry.revision.clone(),
        })
        .collect()
}

/// The components of an area-relative path; the root has none.
pub fn segments(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

/// The last component of a path, or an empty string for the root.
pub fn base_name(path: &str) -> &str {
    segments(path).last().copied().unwrap_or_default()
}

/// The extension including its dot, or an empty string (a leading dot alone is not one).
pub fn extension_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[dot..],
        _ => "",
    }
}
