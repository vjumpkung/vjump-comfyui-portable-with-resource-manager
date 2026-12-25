//! The window labels both editions use.

/// The label of the only window that receives the manager capability.
pub const MANAGER_WINDOW: &str = "manager";

/// The label of the top-level window that hosts the ComfyUI web UI. No capability
/// names this label, so it can never invoke app commands.
pub const COMFYUI_WINDOW: &str = "comfyui";
