//! `app-shell.tsx`: the sidebar, the top bar, the current page and the callbacks that
//! connect the pages.

use std::rc::Rc;

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyView, App, Context, Entity, WeakEntity, Window, div, px};
use presentation::ipc::env_dto::SetupModeDto;

use super::{
    nav::NavId,
    sidebar::{NARROW_BELOW, sidebar},
    theme_toggle::ThemeToggle,
    top_bar::top_bar,
};
use crate::{
    features::{
        comfy_runtime::{CloseRequestDialog, ComfyPage, ComfyPageProps, RuntimeControls},
        custom_nodes::{CustomNodesPage, CustomNodesPageProps},
        downloads::{DownloadsPage, DownloadsPageProps},
        environment::{EnvironmentPage, EnvironmentPageProps},
        gallery::{GalleryPage, GalleryPageProps},
        library::{LibraryPage, LibraryPageProps},
        overview::{OverviewPage, OverviewPageProps},
        settings::{SettingsPage, SettingsPageProps},
    },
    shared::{
        callbacks::{Action, Callback, Callback1},
        stores::Stores,
        theme::body,
    },
};

pub struct Shell {
    nav: NavId,
    page: AnyView,
    controls: Entity<RuntimeControls>,
    theme_toggle: Entity<ThemeToggle>,
    _close_request: Entity<CloseRequestDialog>,
    on_setup: Callback1<SetupModeDto>,
    on_resume: Callback,
}

impl Shell {
    pub fn new(
        on_setup: Callback1<SetupModeDto>,
        on_resume: Callback,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let nav = NavId::default();
        let page = build_page(nav, &on_setup, &on_resume, window, cx);
        Self {
            nav,
            page,
            controls: cx.new(RuntimeControls::new),
            theme_toggle: cx.new(ThemeToggle::new),
            _close_request: cx.new(|cx| CloseRequestDialog::new(window, cx)),
            on_setup,
            on_resume,
        }
    }

    /// Shows a page. Its state is new each time, as a page is mounted anew on the web.
    pub fn navigate(&mut self, nav: NavId, window: &mut Window, cx: &mut Context<Self>) {
        if nav == self.nav {
            return;
        }
        self.nav = nav;
        self.page = build_page(nav, &self.on_setup, &self.on_resume, window, cx);
        cx.notify();
    }
}

/// A callback that opens a page after the caller's update has finished.
fn open(shell: &WeakEntity<Shell>, nav: NavId) -> Callback {
    let shell = shell.clone();
    Rc::new(move |window, cx| {
        let shell = shell.clone();
        window.defer(cx, move |window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.navigate(nav, window, cx));
        });
    })
}

fn stop_comfy() -> Action<()> {
    Rc::new(|cx: &mut App| {
        let runtime = Stores::global(cx).runtime.clone();
        let stopped = runtime.update(cx, |store, cx| store.stop(cx));
        cx.background_spawn(async move { stopped.await.map(|_| ()) })
    })
}

fn build_page(
    nav: NavId,
    on_setup: &Callback1<SetupModeDto>,
    on_resume: &Callback,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyView {
    let shell = cx.weak_entity();
    match nav {
        NavId::Overview => cx
            .new(|cx| OverviewPage::new(OverviewPageProps {}, window, cx))
            .into(),
        NavId::Comfyui => cx
            .new(|cx| ComfyPage::new(ComfyPageProps {}, window, cx))
            .into(),
        NavId::Downloads => {
            let props = DownloadsPageProps {
                on_open_settings: open(&shell, NavId::Settings),
            };
            cx.new(|cx| DownloadsPage::new(props, window, cx)).into()
        }
        NavId::Models => {
            let props = LibraryPageProps {
                on_stop_comfy: stop_comfy(),
            };
            cx.new(|cx| LibraryPage::new(props, window, cx)).into()
        }
        NavId::CustomNodes => {
            let on_setup = on_setup.clone();
            let props = CustomNodesPageProps {
                on_repair: Rc::new(move |window, cx| on_setup(SetupModeDto::Repair, window, cx)),
                on_stop_comfy: stop_comfy(),
                on_restart_comfy: Rc::new(|cx: &mut App| {
                    let runtime = Stores::global(cx).runtime.clone();
                    runtime.update(cx, |store, cx| store.restart(cx))
                }),
                on_open_comfy: open(&shell, NavId::Comfyui),
            };
            cx.new(|cx| CustomNodesPage::new(props, window, cx)).into()
        }
        NavId::Gallery => cx
            .new(|cx| GalleryPage::new(GalleryPageProps {}, window, cx))
            .into(),
        NavId::Environment => {
            let props = EnvironmentPageProps {
                on_setup: on_setup.clone(),
                on_resume: on_resume.clone(),
            };
            cx.new(|cx| EnvironmentPage::new(props, window, cx)).into()
        }
        NavId::Settings => {
            let props = SettingsPageProps {
                on_setup: on_setup.clone(),
            };
            cx.new(|cx| SettingsPage::new(props, window, cx)).into()
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(NARROW_BELOW);
        let shell = cx.weak_entity();
        let select = move |nav, window: &mut Window, cx: &mut App| {
            let _ = shell.update(cx, |shell, cx| shell.navigate(nav, window, cx));
        };
        body(cx)
            .flex()
            .overflow_hidden()
            .child(sidebar(self.nav, narrow, select, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(top_bar(
                        self.controls.clone(),
                        self.theme_toggle.clone(),
                        cx,
                    ))
                    .child(
                        // The id gives every page its own scroll position.
                        div()
                            .id(self.nav.id())
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scrollbar()
                                    .child(div().p_6().child(self.page.clone())),
                            ),
                    ),
            )
    }
}
