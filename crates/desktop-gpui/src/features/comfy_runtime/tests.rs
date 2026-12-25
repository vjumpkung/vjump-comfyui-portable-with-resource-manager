use super::{status::start_disabled, test_support::offline, *};
use gpui_kit::{AnyWindowHandle, TestAppContext, base::Root, size, test::TestWindowExt as _};

/// The page in a window tall enough to show every card.
fn page(cx: &mut TestAppContext) -> (Entity<ComfyPage>, AnyWindowHandle) {
    offline(cx);
    let mut page = None;
    let window = cx.open_window(size(px(1200.), px(3200.)), |w, cx| {
        let view = cx.new(|cx| ComfyPage::new(ComfyPageProps {}, w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    cx.run_until_parked();
    (page.unwrap(), window.into())
}

fn loopback() -> LaunchOptionsDto {
    LaunchOptionsDto {
        port: 8188,
        vram: VramModeDto::Auto,
        attention: AttentionDto::Default,
        preview: PreviewMethodDto::Auto,
        enable_manager: false,
        listen_lan: false,
        extra_args: Vec::new(),
    }
}

#[gpui_kit::test]
fn unticking_lan_withdraws_the_risk_acknowledgement(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    cx.update_window(window, |_, w, cx| {
        page.update(cx, |page, cx| page.options(Ok(loopback()), w, cx));
        w.render_frame(cx);
        w.click("runtime.launch.lan", cx);
        assert_eq!(w.find("runtime.launch.riskAck").checked(), Some(false));
        assert_eq!(w.find("save").disabled(), Some(true));
        w.click("runtime.launch.riskAck", cx);
        assert_eq!(w.find("runtime.launch.riskAck").checked(), Some(true));
        assert_ne!(w.find("save").disabled(), Some(true));

        w.click("runtime.launch.lan", cx);
        assert!(w.try_find("runtime.launch.riskAck").is_none());
        w.click("runtime.launch.lan", cx);
        assert_eq!(w.find("runtime.launch.riskAck").checked(), Some(false));
        assert_eq!(w.find("save").disabled(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_invalid_port_is_reported_on_save_only(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    cx.update_window(window, |_, w, cx| {
        page.update(cx, |page, cx| {
            page.options(Ok(loopback()), w, cx);
            page.port
                .update(cx, |input, cx| input.set_value("70000", w, cx));
        });
        w.render_frame(cx);
        assert!(!page.read(cx).port_invalid);
        assert_ne!(w.find("save").disabled(), Some(true));
        w.click("save", cx);
        assert!(page.read(cx).port_invalid);
        assert!(!page.read(cx).saving);
    })
    .unwrap();
}

#[gpui_kit::test]
fn removing_is_offered_only_for_the_app_section(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    let root = |section: &str| ModelRootDto {
        section: section.into(),
        category: "checkpoints".into(),
        path: "models".into(),
        is_default: false,
    };
    cx.update_window(window, |_, w, cx| {
        for (section, disabled) in [("other", true), ("vjumpkung_desktop", false)] {
            page.update(cx, |page, cx| {
                page.roots = Some(Ok(vec![root(section)]));
                cx.notify()
            });
            w.render_frame(cx);
            let refused = w.find("remove").disabled() == Some(true);
            assert_eq!(refused, disabled, "{section}");
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn the_restart_hint_ends_with_the_running_session(cx: &mut TestAppContext) {
    let (page, window) = page(cx);
    cx.update_window(window, |_, w, cx| {
        page.update(cx, |page, cx| {
            page.path_error = Some(IpcError::new("refused", "no"));
            page.paths_changed(Ok(()));
            assert!(page.path_error.is_none() && page.changed);
            cx.notify()
        });
        // ComfyUI is not running, so there is no session left to restart.
        w.render_frame(cx);
        assert!(!page.read(cx).changed);
    })
    .unwrap();
}

#[test]
fn start_does_not_wait_for_a_pending_stop() {
    let stopping = PendingActions {
        stop: true,
        ..Default::default()
    };
    assert!(!start_disabled(stopping, Some(LifecycleDto::Stopped)));
    assert!(start_disabled(stopping, Some(LifecycleDto::Stopping)));
    assert!(start_disabled(PendingActions::default(), None));
    let starting = PendingActions {
        start: true,
        ..Default::default()
    };
    assert!(start_disabled(starting, Some(LifecycleDto::Stopped)));
}
