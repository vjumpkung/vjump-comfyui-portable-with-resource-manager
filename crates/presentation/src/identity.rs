//! The version this edition reports in the app information, the update status and the
//! diagnostics report.

use std::sync::OnceLock;

static VERSION: OnceLock<String> = OnceLock::new();

/// Overrides the reported version. Call it before composing the state; only the first call counts.
pub fn set_version(version: &str) {
    let _ = VERSION.set(version.to_owned());
}

/// The version set with [`set_version`], or the workspace version.
pub fn version() -> &'static str {
    VERSION
        .get()
        .map_or(env!("CARGO_PKG_VERSION"), String::as_str)
}
