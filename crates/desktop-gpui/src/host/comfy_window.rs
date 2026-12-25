//! The ComfyUI window: a webview in a window of its own, with no way into the application.
//! It shares its profile folder with the Tauri edition and follows the same rules: only the
//! loopback origin is shown, other addresses and new windows go to the system browser, and
//! each download asks where to save.

use std::{
    path::PathBuf,
    sync::{Arc, RwLock},
};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Context, Entity, Global, Task, TitlebarOptions, Window,
    WindowBounds, WindowHandle, WindowOptions, div, px, size,
};
use gpui_webview::WebView;
use presentation::{
    ipc::error::IpcError,
    navigation::{Navigation, browser_url_allowed, navigation},
    runtime,
};
use url::Url;

use super::{opener, shell::window_unavailable};

#[cfg(windows)]
mod save_as;

#[cfg(windows)]
use wry::raw_window_handle::{self as raw, HasWindowHandle};

/// The page the window shows, and whose origin it stays on.
type Origin = Arc<RwLock<Url>>;

struct ComfyView {
    /// Dropped before the window is destroyed.
    webview: Option<Entity<WebView>>,
    /// The profile must outlive the webview that uses it.
    _profile: Option<wry::WebContext>,
}

impl Render for ComfyView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.webview.clone())
    }
}

#[derive(Default)]
struct ComfyWindow {
    window: Option<(AnyWindowHandle, Entity<ComfyView>)>,
    origin: Option<Origin>,
    opening: bool,
}

impl Global for ComfyWindow {}

fn read(origin: &Origin) -> Url {
    origin
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// Only the server this application started, on the loopback address.
fn is_comfy_url(url: &Url) -> bool {
    browser_url_allowed(url) && url.scheme() == "http" && url.host_str() == Some("127.0.0.1")
}

fn open_in_browser(url: Url) {
    runtime::spawn_blocking(move || opener::open_url(&url));
}

/// Shows `url` in the ComfyUI window, opening it if needed. Without a webview the system
/// browser takes its place.
pub fn open(url: Url, data_dir: PathBuf, cx: &mut App) -> Task<Result<(), IpcError>> {
    if !is_comfy_url(&url) {
        return Task::ready(Err(window_unavailable()));
    }
    let comfy = cx.default_global::<ComfyWindow>();
    let origin = match &comfy.origin {
        Some(origin) => {
            *origin
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = url.clone();
            origin.clone()
        }
        None => comfy
            .origin
            .insert(Arc::new(RwLock::new(url.clone())))
            .clone(),
    };
    // A window being opened reads the newest origin when it builds its page.
    if comfy.opening {
        return Task::ready(Ok(()));
    }
    if let Some((window, view)) = comfy.window.clone() {
        let shown = window.update(cx, |_, window, cx| {
            if let Some(webview) = view.read(cx).webview.clone() {
                webview.update(cx, |webview, _| webview.load_url(url.as_str()));
            }
            window.activate_window();
        });
        if shown.is_ok() {
            return Task::ready(Ok(()));
        }
        cx.default_global::<ComfyWindow>().window = None;
    }
    cx.default_global::<ComfyWindow>().opening = true;
    create(origin, data_dir, cx)
}

fn create(origin: Origin, data_dir: PathBuf, cx: &mut App) -> Task<Result<(), IpcError>> {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("ComfyUI".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::centered(None, size(px(800.), px(600.)), cx)),
        app_id: Some(super::single_instance::IDENTIFIER.into()),
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        window.on_window_should_close(cx, |_, cx| {
            release(cx);
            true
        });
        cx.new(|_| ComfyView {
            webview: None,
            _profile: None,
        })
    });
    cx.spawn(async move |cx| {
        // The window is known from here on, so it can be closed while its webview starts.
        let window = opened.await.ok().and_then(|window| {
            cx.update(|cx| {
                let view = window.entity(cx).ok()?;
                cx.default_global::<ComfyWindow>().window = Some((window.into(), view));
                Some(window)
            })
        });
        if let Some(window) = window {
            attach(window, data_dir, &origin, cx);
        }
        cx.update(|cx| finish(window.map(AnyWindowHandle::from), &origin, cx));
        Ok(())
    })
}

/// A window's native handle, to build its webview without borrowing the application.
#[cfg(windows)]
pub(crate) struct Parent(pub(crate) raw::RawWindowHandle);

#[cfg(windows)]
impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<raw::WindowHandle<'_>, raw::HandleError> {
        // SAFETY: taken from an open window just before the webview is built. Should the window
        // close meanwhile, Windows rejects the handle and no webview is made.
        Ok(unsafe { raw::WindowHandle::borrow_raw(self.0) })
    }
}

/// Builds the page and puts it in the window.
///
/// WebView2 runs a message loop of its own while it starts, and that loop runs this thread's
/// other tasks, which borrow the application. So the webview is built from the window's handle
/// while nothing is borrowed.
#[cfg(windows)]
fn attach(window: WindowHandle<ComfyView>, data_dir: PathBuf, origin: &Origin, cx: &mut AsyncApp) {
    let Ok(Some(parent)) = window.update(cx, |_, window, _| {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        Some(Parent(handle.as_raw()))
    }) else {
        return;
    };
    let mut profile = profile(data_dir);
    let start = read(origin);
    let built = page_builder(&mut profile, origin.clone()).build_as_child(&parent);
    let webview = match built {
        Ok(webview) => webview,
        Err(error) => return log_unavailable(&error),
    };
    // Fails when the window was closed while the webview started; the webview goes with it.
    let _ = window.update(cx, |view, window, cx| {
        let webview = cx.new(|cx| WebView::new(webview, window, cx));
        // ComfyUI may have moved to another port while the webview started.
        let current = read(origin);
        if current != start {
            webview.update(cx, |webview, _| webview.load_url(current.as_str()));
        }
        view.webview = Some(webview);
        view._profile = Some(profile);
        cx.notify();
    });
}

/// Builds the page and puts it in the window. GTK needs the setup `WebView::build` does.
#[cfg(not(windows))]
fn attach(window: WindowHandle<ComfyView>, data_dir: PathBuf, origin: &Origin, cx: &mut AsyncApp) {
    let _ = window.update(cx, |view, window, cx| {
        let mut profile = profile(data_dir);
        let built = WebView::build(page_builder(&mut profile, origin.clone()), window, cx);
        match built {
            Ok(webview) => view.webview = Some(cx.new(|_| webview)),
            Err(error) => log_unavailable(&error),
        }
        view._profile = Some(profile);
        cx.notify();
    });
}

/// Shows the finished window, or the system browser when it could not have a webview.
fn finish(window: Option<AnyWindowHandle>, origin: &Origin, cx: &mut App) {
    cx.default_global::<ComfyWindow>().opening = false;
    let Some(window) = window else {
        open_in_browser(read(origin));
        return;
    };
    // Closed while it was opening: nothing is wanted any more.
    let Some((_, view)) = cx
        .default_global::<ComfyWindow>()
        .window
        .clone()
        .filter(|(current, _)| *current == window)
    else {
        return;
    };
    if view.read(cx).webview.is_some() {
        install_downloads(window, &view, cx);
        cx.activate(true);
        let _ = window.update(cx, |_, window, _| window.activate_window());
    } else {
        cx.default_global::<ComfyWindow>().window = None;
        let _ = window.update(cx, |_, window, _| window.remove_window());
        open_in_browser(read(origin));
    }
}

fn profile(data_dir: PathBuf) -> wry::WebContext {
    wry::WebContext::new(Some(data_dir.join("webview/comfyui")))
}

fn log_unavailable(error: &dyn std::fmt::Display) {
    tracing::warn!(%error, "the ComfyUI webview could not be created");
}

/// The page, held to the origin it was opened on.
fn page_builder(profile: &mut wry::WebContext, origin: Origin) -> wry::WebViewBuilder<'_> {
    let start = read(&origin);
    wry::WebViewBuilder::new_with_web_context(profile)
        .with_url(start.as_str())
        .with_navigation_handler(move |target| {
            let Ok(target) = Url::parse(&target) else {
                return false;
            };
            match navigation(&read(&origin), &target) {
                Navigation::Embedded => true,
                Navigation::Browser => {
                    open_in_browser(target);
                    false
                }
                Navigation::Denied => false,
            }
        })
        .with_new_window_req_handler(|target, _| {
            if let Ok(target) = Url::parse(&target) {
                open_in_browser(target);
            }
            wry::NewWindowResponse::Deny
        })
}

#[cfg(windows)]
fn install_downloads(window: AnyWindowHandle, view: &Entity<ComfyView>, cx: &mut App) {
    if let Some(webview) = &view.read(cx).webview {
        let webview = webview.read(cx).handle();
        save_as::install(webview.raw(), window, cx);
    }
}

#[cfg(not(windows))]
fn install_downloads(_: AnyWindowHandle, _: &Entity<ComfyView>, _: &mut App) {}

/// The window is about to go: its webview goes first.
fn release(cx: &mut App) {
    let Some((_, view)) = cx.default_global::<ComfyWindow>().window.take() else {
        return;
    };
    view.update(cx, |view, cx| {
        view.webview = None;
        cx.notify();
    });
    #[cfg(windows)]
    save_as::cancel_pending();
}

pub fn close(cx: &mut App) {
    let Some(window) = cx
        .try_global::<ComfyWindow>()
        .and_then(|comfy| comfy.window.as_ref().map(|(window, _)| *window))
    else {
        return;
    };
    release(cx);
    let _ = window.update(cx, |_, window, _| window.remove_window());
}

/// Moves an open window to the origin ComfyUI now serves. Only an origin change navigates;
/// repeated running updates must not reload the page.
pub fn follow(url: Url, cx: &mut App) {
    let Some(view) = cx
        .try_global::<ComfyWindow>()
        .and_then(|comfy| comfy.window.as_ref().map(|(_, view)| view.clone()))
    else {
        return;
    };
    let same = view
        .read(cx)
        .webview
        .as_ref()
        .and_then(|webview| webview.read(cx).url().ok())
        .and_then(|current| Url::parse(&current).ok())
        .is_some_and(|current| current.origin() == url.origin());
    if !same {
        // The window exists, so its profile folder is not needed again.
        open(url, PathBuf::new(), cx).detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_loopback_server_is_shown() {
        let parse = |url| Url::parse(url).unwrap();
        assert!(is_comfy_url(&parse("http://127.0.0.1:8188/")));
        for other in [
            "https://127.0.0.1:8188/",
            "http://localhost:8188/",
            "http://user@127.0.0.1:8188/",
            "http://example.com/",
            "file:///C:/index.html",
        ] {
            assert!(!is_comfy_url(&parse(other)), "{other}");
        }
    }
}
