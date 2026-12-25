//! `ui/src/app`: which screen the manager window shows, the shell around the pages and the
//! callbacks that connect the features.

mod curated_review;
mod language_control;
mod manager;
mod nav;
mod root_recovery;
mod setup_frame;
mod shell;
#[cfg(test)]
mod shell_tests;
mod sidebar;
mod theme_toggle;
mod top_bar;
mod workspace;

pub use manager::ManagerView;
