//! Asks where to save each download the ComfyUI page starts (for example Export workflow).
//! The handler takes a deferral, shows a Save As dialog and then sets the chosen path or
//! cancels; closing the window cancels any download still waiting.

use std::{
    cell::RefCell,
    collections::HashMap,
    future::Future,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use gpui_kit::{AnyWindowHandle, App};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use webview2_com::{
    DownloadStartingEventHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_4, ICoreWebView2Deferral, ICoreWebView2DownloadStartingEventArgs,
    },
    take_pwstr,
};
use windows_core::{HSTRING, Interface, PWSTR};
use wry::WebViewExtWindows as _;

use crate::host::picker;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

thread_local! {
    // Downloads waiting for the dialog, keyed by id. The COM objects stay on the UI thread;
    // only the id travels to the task that shows the dialog.
    static PENDING: RefCell<HashMap<u64, (ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral)>> = RefCell::default();
}

struct Prompt {
    id: u64,
    suggested: Option<PathBuf>,
}

/// Registers the handler on `webview`, whose window is `window`.
pub(super) fn install(webview: &wry::WebView, window: AnyWindowHandle, cx: &mut App) {
    let (prompts, mut incoming) = unbounded_channel::<Prompt>();
    if let Err(error) = register(webview, prompts) {
        tracing::warn!(%error, "the ComfyUI download prompt could not be installed");
        return;
    }
    // Ends when the webview, and with it the handler that sends, is gone.
    cx.spawn(async move |cx| {
        while let Some(prompt) = incoming.recv().await {
            let chosen = cx.update(|cx| ask(prompt.suggested.as_deref(), window, cx));
            cx.foreground_executor()
                .spawn(async move {
                    let path = chosen
                        .await
                        .map(|file| file.path().to_path_buf())
                        .filter(|path| path.is_absolute());
                    finish(prompt.id, path);
                })
                .detach();
        }
    })
    .detach();
}

fn register(webview: &wry::WebView, prompts: UnboundedSender<Prompt>) -> windows_core::Result<()> {
    // SAFETY: called on the UI thread that created the webview.
    let core = unsafe { webview.controller().CoreWebView2()? }.cast::<ICoreWebView2_4>()?;
    let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            take(args, &prompts)?;
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: the webview keeps the handler alive until it is destroyed.
    unsafe { core.add_DownloadStarting(&handler, &mut token) }
}

// Runs inside the WebView2 event on the UI thread: never block or enter GPUI here.
fn take(
    args: ICoreWebView2DownloadStartingEventArgs,
    prompts: &UnboundedSender<Prompt>,
) -> windows_core::Result<()> {
    // SAFETY: the event arguments are valid on this thread, and the deferral keeps them so
    // until it is completed.
    let deferral = unsafe { args.GetDeferral()? };
    let mut suggested = PWSTR::null();
    let suggested = unsafe { args.ResultFilePath(&mut suggested) }
        .map(|()| PathBuf::from(take_pwstr(suggested)))
        .ok();
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    PENDING.with_borrow_mut(|pending| pending.insert(id, (args, deferral)));
    if prompts.send(Prompt { id, suggested }).is_err() {
        finish(id, None);
    }
    Ok(())
}

fn ask(
    suggested: Option<&Path>,
    window: AnyWindowHandle,
    cx: &mut App,
) -> impl Future<Output = Option<rfd::FileHandle>> + use<> {
    let mut dialog = picker::dialog(Some(window), cx);
    if let Some(suggested) = suggested {
        if let Some(name) = suggested.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        if let Some(folder) = suggested.parent() {
            dialog = dialog.set_directory(folder);
        }
    }
    dialog.save_file()
}

// UI thread: the window is gone, so any download still waiting for its dialog is cancelled.
pub(super) fn cancel_pending() {
    for (args, deferral) in PENDING.take().into_values() {
        // SAFETY: the arguments stay on the thread that received them.
        let _ = unsafe { args.SetCancel(true) };
        let _ = unsafe { deferral.Complete() };
    }
}

// UI thread: sets the chosen path, or cancels, and completes the deferral exactly once.
fn finish(id: u64, path: Option<PathBuf>) {
    let Some((args, deferral)) = PENDING.with_borrow_mut(|pending| pending.remove(&id)) else {
        return;
    };
    let saved = path.is_some_and(|path| {
        // SAFETY: the arguments stay on the thread that received them.
        unsafe { args.SetResultFilePath(&HSTRING::from(path.as_path())) }.is_ok()
    });
    if !saved {
        let _ = unsafe { args.SetCancel(true) };
    }
    // SAFETY: each deferral is removed from the map before it is completed.
    if let Err(error) = unsafe { deferral.Complete() } {
        tracing::warn!(%error, "a ComfyUI download could not be completed");
    }
}
