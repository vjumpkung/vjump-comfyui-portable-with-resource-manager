//! A backend whose services are unavailable, so page tests touch no install or keyring.
use crate::shared::{backend::Backend, stores::Stores};
use application::settings::{
    CredentialBackend, CredentialPresence, CredentialStore, CredentialStoreError,
    PendingCredentialRef,
};
use async_trait::async_trait;
use domain::settings::CredentialKind;
use gpui_kit::TestAppContext;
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
