//! Native file and folder pickers behind a small trait, so the commands stay testable. Each
//! edition supplies the adapter.

use std::path::PathBuf;

use async_trait::async_trait;

#[async_trait]
pub trait FilePicker: Send + Sync {
    async fn pick_folder(&self, title: Option<String>) -> Option<PathBuf>;
    /// `extensions` are file extensions without the dot; an empty list shows every file.
    async fn pick_file(&self, title: Option<String>, extensions: Vec<String>) -> Option<PathBuf>;
}
