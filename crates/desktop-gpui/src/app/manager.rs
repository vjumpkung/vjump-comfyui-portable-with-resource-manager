//! `boot-gate.tsx`: the loading screen until the backend is composed.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Window, div};

use super::workspace::Workspace;
use crate::shared::{
    backend::Backend,
    stores::Stores,
    theme,
    ui::{LoadingScreen, SmoothWheel},
};

/// The root view of the manager window.
pub struct ManagerView {
    workspace: Option<Entity<Workspace>>,
    wheel: SmoothWheel,
}

impl ManagerView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_global_in::<Backend>(window, |this, window, cx| this.boot(window, cx))
            .detach();
        let mut this = Self {
            workspace: None,
            wheel: SmoothWheel::default(),
        };
        this.boot(window, cx);
        this
    }

    fn boot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.workspace.is_none() && Backend::is_installed(cx) {
            if !cx.has_global::<Stores>() {
                Stores::install(cx);
            }
            self.workspace = Some(cx.new(|cx| Workspace::new(window, cx)));
            cx.notify();
        }
    }
}

impl Render for ManagerView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::body(cx)
            .child(self.wheel.clone())
            .map(|body| match &self.workspace {
                Some(workspace) => body.child(div().size_full().child(workspace.clone())),
                None => body.child(LoadingScreen),
            })
    }
}
