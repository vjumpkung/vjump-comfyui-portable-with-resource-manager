//! Exercise page mounting and teardown without a system window, install or keyring.
use super::{nav::NAV, shell::Shell};
use crate::shared::{backend::Backend, stores::Stores};
use application::settings::{
    CredentialBackend, CredentialPresence, CredentialStore, CredentialStoreError,
    PendingCredentialRef,
};
use async_trait::async_trait;
use domain::settings::CredentialKind;
use gpui_kit::{AppContext, TestAppContext, base::Root};
use presentation::{
    picker::FilePicker,
    state::{AppState, RecoveryInfo},
};
use std::{path::PathBuf, rc::Rc, sync::Arc};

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

#[gpui_kit::test]
fn every_page_mounts_while_services_are_unavailable(cx: &mut TestAppContext) {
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
    let mut shell = None;
    let window = cx.add_window(|w, cx| {
        let view = cx.new(|cx| Shell::new(Rc::new(|_, _, _| {}), Rc::new(|_, _| {}), w, cx));
        shell = Some(view.clone());
        Root::new(view, w, cx)
    });
    let shell = shell.unwrap();
    for page in NAV {
        window
            .update(cx, |_, w, cx| {
                shell.update(cx, |s, cx| s.navigate(page, w, cx))
            })
            .unwrap();
        cx.refresh().unwrap();
        cx.run_until_parked();
    }
}
