//! A backend whose services are unavailable, so page tests touch no install or keyring.
use crate::shared::{backend::Backend, stores::Stores};
use application::settings::{
    CredentialBackend, CredentialPresence, CredentialStore, CredentialStoreError,
    PendingCredentialRef,
};
use async_trait::async_trait;
use domain::settings::CredentialKind;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyView, AnyWindowHandle, App, Context, Entity, Pixels, Size, TestAppContext, Window,
    base::Root, div,
};
use presentation::{
    picker::FilePicker,
    state::{AppState, RecoveryInfo},
};
use std::{path::PathBuf, sync::Arc};

struct Offline;
#[async_trait]
impl FilePicker for Offline {
    async fn pick_folder(&self, _: Option<String>) -> Option<PathBuf> {
        unreachable!()
    }
    async fn pick_file(&self, _: Option<String>, _: Vec<String>) -> Option<PathBuf> {
        unreachable!()
    }
}
#[async_trait]
impl CredentialStore for Offline {
    async fn commit(
        &self,
        _: CredentialKind,
        _: PendingCredentialRef,
    ) -> Result<(), CredentialStoreError> {
        unreachable!()
    }
    async fn clear(&self, _: CredentialKind) -> Result<(), CredentialStoreError> {
        unreachable!()
    }
    async fn status(&self, _: CredentialKind) -> Result<CredentialPresence, CredentialStoreError> {
        Ok(CredentialPresence::NotSet)
    }
    fn backend(&self) -> CredentialBackend {
        CredentialBackend::SessionMemory
    }
}

pub(crate) fn offline(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        crate::init(cx);
        let state = AppState::new(
            Err(RecoveryInfo {
                code: "root_missing".into(),
                message: "offline".into(),
                root: None,
            }),
            Arc::new(Offline),
            Default::default(),
            Arc::new(Offline),
            PathBuf::new(),
        );
        Backend::install(Arc::new(state), cx);
        Stores::install(cx);
    });
}

/// Draws the window, acts on it and lets the effects settle.
pub(crate) fn act<R>(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    action: impl FnOnce(&mut Window, &mut App) -> R,
) -> R {
    let result = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            action(window, cx)
        })
        .expect("window");
    cx.run_until_parked();
    result
}

/// A view in a scrolling page, as the workspace holds it.
struct Scrolling(AnyView);

impl Render for Scrolling {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .overflow_y_scrollbar()
            .child(self.0.clone())
    }
}

/// Opens a page in a window of `size`.
pub(crate) fn open_page<V: Render>(
    cx: &mut TestAppContext,
    size: Size<Pixels>,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> (Entity<V>, AnyWindowHandle) {
    let mut page = None;
    let window = cx.open_window(size, |window, cx| {
        let view = cx.new(|cx| build(window, cx));
        page = Some(view.clone());
        let scrolling = cx.new(|_| Scrolling(view.into()));
        Root::new(scrolling, window, cx)
    });
    (page.unwrap(), window.into())
}
