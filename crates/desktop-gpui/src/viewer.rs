//! Dedicated gallery window. It has no IPC bridge and shares no page with ComfyUI.
use crate::shared::{backend::Backend, i18n::t};
use gpui_kit::{
    App, Context, Entity, Global, TitlebarOptions, Window, WindowBounds, WindowHandle,
    WindowOptions, div, prelude::*, px, rgb, size,
};
use gpui_webview::WebView;
use presentation::{
    gallery_media,
    ipc::gallery_dto::{GalleryAreaDto, GalleryEntryDto, GalleryMediaKindDto},
    runtime,
    windows::MANAGER_WINDOW,
};
use wry::http::{Response, StatusCode};

#[cfg(windows)]
const PAGE: &str = "http://preview.localhost/";
#[cfg(not(windows))]
const PAGE: &str = "preview://localhost/";

const HTML: &[u8] = br#"<!doctype html><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; connect-src 'self' blob: data:; img-src 'self' blob: data:; media-src 'self'; base-uri 'none'; form-action 'none'">
<style>body{margin:0;background:#1f252c;color:#e0e5ec}#viewer{display:grid;place-items:center}
#viewer, #viewer>div,video,canvas{height:100vh;width:100vw;overflow:hidden}</style>
<div id="viewer"></div><script src="/viewer.js"></script>"#;
const SCRIPT: &[u8] = include_bytes!("../../../ui/dist-viewer/viewer.js");

#[derive(Default)]
struct Active {
    window: Option<WindowHandle<Preview>>,
    generation: u64,
}
impl Global for Active {}
struct Preview {
    web: Option<Entity<WebView>>,
    /// The webview could not be created.
    failed: bool,
    error: gpui_kit::SharedString,
}
impl Render for Preview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // The page's own colours, so nothing flashes while the webview starts.
        div()
            .size_full()
            .bg(rgb(0x1f252c))
            .text_color(rgb(0xe0e5ec))
            .children(self.web.clone())
            .when(self.failed, |this| this.p_6().child(self.error.clone()))
    }
}

pub fn close(cx: &mut App) {
    let active = cx.default_global::<Active>();
    active.generation += 1;
    if let Some(handle) = active.window.take() {
        let _ = handle.update(cx, |view, w, _| {
            view.web = None;
            w.remove_window();
        });
    }
}

/// Closes the window [`open`] returned `generation` for, unless a newer one replaced it.
pub fn close_if(generation: u64, cx: &mut App) {
    if cx.default_global::<Active>().generation == generation {
        close(cx);
    }
}

fn in_area(area: GalleryAreaDto, path: &str) -> bool {
    // glTF files may reference neighbouring textures, but never the other area.
    path.starts_with(match area {
        GalleryAreaDto::Input => "/input/",
        GalleryAreaDto::Output => "/output/",
    })
}

/// Plays or renders `entry` in a window of its own, replacing an earlier one.
pub fn open(entry: &GalleryEntryDto, cx: &mut App) -> u64 {
    close(cx);
    let generation = cx.global::<Active>().generation;
    let state = Backend::state(cx);
    let error = t(
        cx,
        if entry.media == GalleryMediaKindDto::Model3d {
            "gallery.preview.failed3d"
        } else {
            "gallery.preview.failed"
        },
    );
    let area = entry.location.area;
    let metadata = serde_json::json!({"entry": entry,"error":error.to_string()}).to_string();
    let opened = cx.open_window(
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(entry.name.clone().into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::centered(None, size(px(896.), px(560.)), cx)),
            ..Default::default()
        },
        move |window, cx| {
            let view = cx.new(|_| Preview {
                web: None,
                failed: false,
                error,
            });
            // The webview goes before its window does.
            let closing = view.downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                let _ = closing.update(cx, |view, _| view.web = None);
                true
            });
            view
        },
    );
    cx.spawn(async move |cx| {
        let Ok(window) = opened.await else { return };
        if !cx.update(|cx| {
            let active = cx.default_global::<Active>();
            if generation != active.generation {
                return false;
            }
            active.window = Some(window);
            true
        }) {
            let _ = window.update(cx, |_, w, _| w.remove_window());
            return;
        }
        let builder = wry::WebViewBuilder::new()
            .with_url(PAGE)
            .with_incognito(true)
            .with_navigation_handler(|url| url == PAGE)
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_asynchronous_custom_protocol("preview".into(), move |_, request, responder| {
                let asset = match request.uri().path() {
                    "/" => Some(("text/html", HTML)),
                    "/viewer.js" => Some(("text/javascript", SCRIPT)),
                    "/entry.json" => Some(("application/json", metadata.as_bytes())),
                    _ => None,
                };
                if let Some((mime, body)) = asset {
                    responder.respond(
                        Response::builder()
                            .header("Content-Type", mime)
                            .header("Cache-Control", "no-store")
                            .body(body.to_vec())
                            .unwrap(),
                    );
                    return;
                }
                if !in_area(area, request.uri().path()) {
                    responder.respond(gallery_media::empty(StatusCode::FORBIDDEN));
                    return;
                }
                let state = state.clone();
                runtime::spawn(async move {
                    let response = match state.services() {
                        Ok(s) => {
                            gallery_media::serve(&s.gallery.open_media, MANAGER_WINDOW, &request)
                                .await
                        }
                        Err(_) => gallery_media::empty(StatusCode::SERVICE_UNAVAILABLE),
                    };
                    responder.respond(response);
                });
            });
        // WebView2 can re-enter the message loop, so build outside the GPUI borrow.
        #[cfg(windows)]
        let built = {
            use wry::raw_window_handle::HasWindowHandle;
            let Ok(Some(parent)) = window.update(cx, |_, w, _| {
                Some(crate::host::comfy_window::Parent(
                    HasWindowHandle::window_handle(w).ok()?.as_raw(),
                ))
            }) else {
                return;
            };
            builder.build_as_child(&parent)
        };
        let _ = window.update(cx, |view, w, cx| {
            #[cfg(windows)]
            let web = built.ok().map(|web| cx.new(|cx| WebView::new(web, w, cx)));
            #[cfg(not(windows))]
            let web = WebView::build(builder, w, cx)
                .ok()
                .map(|web| cx.new(|_| web));
            view.failed = web.is_none();
            view.web = web;
            cx.notify();
        });
    })
    .detach();
    generation
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewer_only_requests_resources_in_the_selected_area() {
        assert!(in_area(GalleryAreaDto::Output, "/output/sub/texture.png"));
        for path in ["/input/file", "/output-other/file", "//output/file"] {
            assert!(!in_area(GalleryAreaDto::Output, path));
        }
    }

    #[test]
    fn bundled_viewer_has_no_tauri_bridge() {
        let source = std::str::from_utf8(SCRIPT).unwrap();
        assert!(!source.contains("__TAURI_INTERNALS__"));
        assert!(source.contains("/entry.json"));
    }
}
