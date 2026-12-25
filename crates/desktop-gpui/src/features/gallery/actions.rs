//! `use-gallery.ts`: error wording, batch reports and changes that refetch the listing.

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::{App, SharedString, Styled as _, Task, WeakEntity, Window};
use presentation::{
    commands::gallery::gallery_reveal,
    ipc::{
        error::IpcError,
        gallery_dto::{GalleryBatchReportDto, GalleryItemOutcomeDto, GalleryLocationDto},
    },
};

use super::{GalleryPage, format};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    theme::RADIUS_LG,
    ui::{Lucide, error_message, icon, toast},
};

/// How many failed items a report names before it summarizes the rest.
const MAX_LISTED: usize = 5;

/// The sanitized message, with a stale reference turned into a request to refresh.
pub fn message(cx: &App, error: &IpcError) -> SharedString {
    if error.code == "gallery_stale" {
        t(cx, "gallery.error.stale")
    } else {
        error_message(cx, error)
    }
}

/// A busy backend is toasted instead of shown inline, so a dialog stays retryable.
pub fn is_busy(error: &IpcError) -> bool {
    error.code == "gallery_busy"
}

pub fn count(cx: &App, key: &'static str, n: usize) -> SharedString {
    tf(cx, key, &[("count", n.into())])
}

/// Shows an entry or folder in the system file manager; a failure becomes a toast.
pub fn reveal(location: GalleryLocationDto, window: &mut Window, cx: &mut App) {
    let task = Backend::call(cx, move |state| async move {
        gallery_reveal(&state, location).await
    });
    window
        .spawn(cx, async move |cx| {
            if let Err(error) = task.await {
                let _ = cx.update(|window, cx| {
                    let text = error_message(cx, &error);
                    toast::error(window, cx, text);
                });
            }
        })
        .detach();
}

/// Runs a change to its end, even if its dialog is gone, then refetches the listing.
pub fn mutate<T: 'static>(
    task: Task<Result<T, IpcError>>,
    page: WeakEntity<GalleryPage>,
    window: &mut Window,
    cx: &mut App,
    done: impl FnOnce(Result<T, IpcError>, &mut Window, &mut App) + 'static,
) {
    window
        .spawn(cx, async move |cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                if let Err(error) = &result
                    && is_busy(error)
                {
                    let text = error_message(cx, error);
                    toast::error(window, cx, text);
                }
                done(result, window, cx);
                let _ = page.update(cx, |page, cx| page.load(cx));
            });
        })
        .detach();
}

#[derive(Clone, Copy, Debug)]
pub enum Batch {
    Move,
    Copy,
    Delete,
}

/// What a batch report says: what worked, and by name what did not.
#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub success: Option<SharedString>,
    pub info: Option<SharedString>,
    /// Title and the failed items, joined.
    pub problems: Option<(SharedString, SharedString)>,
}

pub fn summarize(report: &GalleryBatchReportDto, action: Batch, cx: &App) -> Summary {
    use GalleryItemOutcomeDto::{Failed, SourceRetained, Succeeded};

    let succeeded = report
        .results
        .iter()
        .filter(|item| item.outcome == Succeeded)
        .count();
    let problems: Vec<_> = report
        .results
        .iter()
        .filter(|item| matches!(item.outcome, Failed | SourceRetained))
        .collect();
    let mut summary = Summary::default();
    if succeeded > 0 {
        let key = match action {
            Batch::Move => "gallery.report.moved",
            Batch::Copy => "gallery.report.copied",
            Batch::Delete => "gallery.report.deleted",
        };
        summary.success = Some(count(cx, key, succeeded));
    } else if problems.is_empty() {
        summary.info = Some(t(cx, "gallery.report.unchanged"));
    }
    if problems.is_empty() {
        return summary;
    }
    let mut lines: Vec<String> = problems
        .iter()
        .take(MAX_LISTED)
        .map(|item| {
            let reason = match &item.error {
                Some(error) if error.code == "gallery_repository_file" => {
                    t(cx, "common.repositoryFile").to_string()
                }
                Some(error) => error.message.clone(),
                None if item.outcome == SourceRetained => {
                    t(cx, "gallery.report.sourceRetained").to_string()
                }
                None => t(cx, "common.operationError").to_string(),
            };
            format!("{}: {reason}", format::base_name(&item.source.path))
        })
        .collect();
    if problems.len() > MAX_LISTED {
        lines.push(count(cx, "gallery.more", problems.len() - MAX_LISTED).to_string());
    }
    summary.problems = Some((
        count(cx, "gallery.report.problems", problems.len()),
        lines.join("; ").into(),
    ));
    summary
}

pub fn report(report: &GalleryBatchReportDto, action: Batch, window: &mut Window, cx: &mut App) {
    let summary = summarize(report, action, cx);
    if let Some(text) = summary.success {
        toast::success(window, cx, text);
    }
    if let Some(text) = summary.info {
        toast::info(window, cx, text);
    }
    if let Some((title, description)) = summary.problems {
        // The shared toast has no description line.
        let note = Notification::new()
            .title(title)
            .message(description)
            .icon(icon(Lucide::OctagonX))
            .rounded(RADIUS_LG);
        window.push_notification(note, cx);
    }
}
