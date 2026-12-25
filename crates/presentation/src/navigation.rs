//! Which pages the ComfyUI window may load and which go to the system browser.

use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Navigation {
    Embedded,
    Browser,
    Denied,
}

pub fn browser_url_allowed(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some()
}

pub fn navigation(origin: &Url, target: &Url) -> Navigation {
    if !browser_url_allowed(target) {
        Navigation::Denied
    } else if target.origin() == origin.origin() {
        Navigation::Embedded
    } else {
        Navigation::Browser
    }
}
