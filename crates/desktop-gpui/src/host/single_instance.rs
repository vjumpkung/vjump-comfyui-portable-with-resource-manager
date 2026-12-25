//! One manager per user session, shared with the Tauri edition: the same names and messages
//! as `tauri-plugin-single-instance` 2.5.3, so that either edition can hand a second launch
//! to the other. Both open the same install root, so this is its only guard.

#[cfg_attr(windows, path = "single_instance/windows.rs")]
#[cfg_attr(target_os = "linux", path = "single_instance/linux.rs")]
mod platform;

pub use platform::{Instance, acquire};

/// The identifier of the Tauri application.
pub const IDENTIFIER: &str = "dev.vjump.comfyui-desktop";

/// How long a second launch looks for the running manager before giving up.
pub const WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// What this launch is.
pub enum Acquired {
    /// The only one; keep the guard until the process ends.
    Primary(Instance),
    /// The running manager was told to show itself.
    Secondary,
    /// Another process holds the name but does not answer. Starting anyway would put two
    /// processes on one root.
    Unresponsive,
}
