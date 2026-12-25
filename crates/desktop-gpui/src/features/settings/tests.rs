use super::*;
use crate::features::comfy_runtime::test_support::offline;
use gpui_kit::{AnyWindowHandle, TestAppContext, base::Root, size, test::TestWindowExt as _};
use std::rc::Rc;

/// The page in a window tall enough to show every card.
fn page(cx: &mut TestAppContext) -> (Entity<SettingsPage>, AnyWindowHandle) {
    offline(cx);
    let mut page = None;
    let window = cx.open_window(size(px(1200.), px(3200.)), |w, cx| {
        let props = SettingsPageProps {
            on_setup: Rc::new(|_, _, _| {}),
        };
        let view = cx.new(|cx| SettingsPage::new(props, w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    (page.unwrap(), window.into())
}

fn stored() -> SettingsDto {
    SettingsDto {
        download_concurrency: 2,
        hf_engine: HfEngineDto::HfCli,
        close_behavior: CloseBehaviorDto::Ask,
        theme: ThemeDto::System,
        language: LanguageDto::En,
        registry_cache_ttl: 24,
        bandwidth_cap_kib_s: Some(128),
        skip_security_confirmations: false,
    }
}

#[gpui_kit::test]
fn zero_bandwidth_is_refused_and_the_draft_survives(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    cx.update_window(window, |_, w, cx| {
        page.update(cx, |page, cx| {
            page.adopt(stored(), w, cx);
            let cap = page.draft.as_ref().unwrap().inputs[2].clone();
            cap.update(cx, |input, cx| input.set_value("0", w, cx));
        });
        w.render_frame(cx);
        w.click("save-settings", cx);
        page.update(cx, |page, cx| {
            assert_eq!(page.draft.as_ref().unwrap().invalid, [false, false, true]);
            assert!(!page.store.read(cx).saving());
            // The same stored value leaves the typed text alone; a new one starts over.
            page.adopt(stored(), w, cx);
            let cap = page.draft.as_ref().unwrap().inputs[2].clone();
            assert_eq!(cap.read(cx).value(), "0");
            let changed = SettingsDto {
                bandwidth_cap_kib_s: None,
                ..stored()
            };
            page.adopt(changed, w, cx);
            let cap = page.draft.as_ref().unwrap().inputs[2].clone();
            assert_eq!(cap.read(cx).value(), "");
        });
    })
    .unwrap();
}

#[gpui_kit::test]
fn skipping_security_confirmations_is_off_until_ticked(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    cx.update_window(window, |_, w, cx| {
        page.update(cx, |page, cx| page.adopt(stored(), w, cx));
        w.render_frame(cx);
        assert_eq!(w.find("skip-security").checked(), Some(false));
        w.click("skip-security", cx);
        assert_eq!(w.find("skip-security").checked(), Some(true));
        let page = page.read(cx);
        assert!(
            page.draft
                .as_ref()
                .unwrap()
                .value
                .skip_security_confirmations
        );
        assert!(!page.store.read(cx).saving());
    })
    .unwrap();
}

#[gpui_kit::test]
fn cache_is_deleted_only_after_confirmation(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    cx.update_window(window, |_, w, cx| {
        w.render_frame(cx);
        assert!(w.try_find("cache-delete").is_none());
        w.click("clear-cache", cx);
        w.click("cache-cancel", cx);
        assert!(!page.read(cx).clearing);
        w.click("clear-cache", cx);
        w.click("cache-delete", cx);
        assert!(page.read(cx).clearing);
        assert_eq!(w.find("clear-cache").disabled(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn updates_offer_nothing_until_configured_and_again_after_a_failure(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    let status = |configured| UpdateStatusDto {
        configured,
        current_version: "1.0.0".into(),
    };
    cx.update_window(window, |_, w, cx| {
        page.update(cx, |page, cx| {
            page.updates.status = Some(status(false));
            cx.notify()
        });
        w.render_frame(cx);
        assert!(w.try_find("check-update").is_none());
        page.update(cx, |page, cx| {
            page.updates.status = Some(status(true));
            page.updates.checked = true;
            page.updates.offer = Some(UpdateOfferDto {
                update_id: "update-7".into(),
                version: "1.1.0".into(),
                date: None,
                notes: None,
            });
            cx.notify()
        });
        w.render_frame(cx);
        assert_ne!(w.find("install").disabled(), Some(true));
        page.update(cx, |page, cx| {
            page.install_failed(IpcError::new("update_signature", "bad signature"));
            cx.notify()
        });
        w.render_frame(cx);
        assert!(w.try_find("install").is_none());
        assert_ne!(w.find("check-update").disabled(), Some(true));
        assert!(page.read(cx).updates.install_error.is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_report_shows_only_when_the_clipboard_refused_it(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    cx.update_window(window, |_, w, cx| {
        page.update(cx, |page, cx| {
            page.copied(Err(IpcError::new("diagnostics", "failed")), w, cx);
            assert!(page.report.is_none());
            page.copied(Ok((false, "REDACTED REPORT".into())), w, cx);
            let report = page.report.as_ref().unwrap();
            assert_eq!(report.read(cx).value(), "REDACTED REPORT");
            page.copied(Ok((true, "REDACTED REPORT".into())), w, cx);
            assert!(page.report.is_none());
        });
    })
    .unwrap();
}
