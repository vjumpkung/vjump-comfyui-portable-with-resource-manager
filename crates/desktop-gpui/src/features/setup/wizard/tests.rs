//! `setup-wizard.test.tsx`, driven through the rendered wizard.

use gpui_kit::{
    TestAppContext, WindowHandle,
    base::Root,
    test::{TestQueryExt as _, TestWindowExt as _},
};

use super::super::testing::*;
use super::*;

#[test]
fn drafts_require_version_one_and_accept_legacy_tag() {
    assert_eq!(
        comfy_source(&draft(Some(r#"{"version":1,"useTag":true}"#))),
        "tag"
    );
    assert_eq!(
        comfy_source(&draft(Some(
            r#"{"version":1,"useTag":true,"comfySource":"master"}"#
        ))),
        "master"
    );
    for raw in [
        "bad",
        r#"{"version":2,"comfySource":"tag"}"#,
        r#"{"version":1,"useTag":"yes"}"#,
    ] {
        assert_eq!(comfy_source(&draft(Some(raw))), "latest")
    }
}

#[test]
fn versions_compare_major_and_minor_only() {
    assert_eq!(minor("3.12.1"), minor("3.12.9"));
    assert_ne!(minor("3.1"), minor("3.10"))
}

#[test]
fn empty_selection_is_preserved() {
    let mut ids = vec![];
    change(&mut ids, "cuda", true);
    change(&mut ids, "cuda", true);
    assert_eq!(ids, ["cuda"]);
    change(&mut ids, "cuda", false);
    assert!(ids.is_empty())
}

fn wizard(
    cx: &mut TestAppContext,
    status: SetupStatusDto,
    mode: Option<Mode>,
) -> (WindowHandle<Root>, Entity<SetupWizard>) {
    install(cx, status);
    let props = SetupWizardProps {
        request: mode.map(|mode| WizardRequest {
            mode,
            resume: false,
        }),
        on_close: refresh(),
        refresh: refresh(),
        render_curated_review: Rc::new(|_, _, _| div().into_any_element()),
        language_control: Rc::new(|_, _, _| div().into_any_element()),
    };
    open(cx, |w, cx| SetupWizard::new(props, w, cx))
}

/// Answers the wizard's queries with fixtures; the offline answers still under way are dropped.
fn answer(
    cx: &mut TestAppContext,
    view: &Entity<SetupWizard>,
    stage: usize,
    profiles: Vec<ProfileDto>,
    nodes: Vec<CuratedNodeDto>,
) {
    view.update(cx, |v, cx| {
        v.stage = stage;
        v.probe = Probe {
            key: Some((status(cx).install_root, None)),
            request: v.probe.request + 1,
            fetching: false,
            hardware: Some(hardware()),
            profiles: Some(profiles),
            ..Probe::default()
        };
        v.catalog_request += 1;
        v.catalog = Some(nodes);
        v.catalog_error = None;
        cx.notify()
    });
    cx.run_until_parked();
}

fn request(cx: &mut TestAppContext, view: &Entity<SetupWizard>) -> SetupRequestDto {
    cx.read(|cx| {
        let v = view.read(cx);
        let chosen = v.chosen(&status(cx), cx).expect("a profile is chosen");
        v.request(chosen, cx)
    })
}

fn next_disabled(cx: &mut TestAppContext, window: WindowHandle<Root>) -> bool {
    frame(cx, window, |w, _| {
        w.find("setup-next").disabled() == Some(true)
    })
}

#[gpui_kit::test]
fn first_run_ticks_manager_and_no_curated_nodes(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    answer(
        cx,
        &view,
        4,
        vec![profile("default")],
        vec![node("a", None)],
    );
    frame(cx, window, |w, _| {
        assert_eq!(w.find("manager").checked(), Some(true));
        assert_eq!(w.find("curated-a").checked(), Some(false));
        assert_eq!(w.find("clean-cache").checked(), Some(false));
    });
    let request = request(cx, &view);
    assert!(request.install_manager && request.curated_nodes.is_empty());
    assert!(request.third_party_consent);
    assert!(!request.allow_source_builds && !request.confirm_adopted_changes);
    assert_eq!(request.comfyui_ref, ComfyRefDto::Latest);
}

#[gpui_kit::test]
fn other_modes_keep_the_checkout_and_grant_no_consent(cx: &mut TestAppContext) {
    let mut status = setup_status();
    status.active_env = Some(environment());
    let (window, view) = wizard(cx, status, Some(Mode::ChangeTorch));
    answer(cx, &view, 4, vec![profile("default")], vec![]);
    frame(cx, window, |w, _| {
        assert_eq!(w.find("manager").checked(), Some(false));
    });
    frame(cx, window, |w, cx| w.click("manager", cx));
    let request = request(cx, &view);
    assert_eq!(request.comfyui_ref, ComfyRefDto::KeepCurrent);
    assert!(request.install_manager && !request.third_party_consent);
}

#[gpui_kit::test]
fn unavailable_curated_nodes_cannot_be_ticked_or_sent(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    let nodes = vec![node("a", None), node("blocked", Some("tracks cache files"))];
    answer(cx, &view, 4, vec![profile("default")], nodes);
    frame(cx, window, |w, cx| {
        assert_eq!(w.find("curated-blocked").disabled(), Some(true));
        w.click("curated-a", cx);
        w.click("curated-blocked", cx);
    });
    frame(cx, window, |w, _| {
        assert_eq!(w.find("curated-a").checked(), Some(true));
        assert_eq!(w.find("curated-blocked").checked(), Some(false));
    });
    let request = request(cx, &view);
    assert_eq!(request.curated_nodes, ["a"]);
    assert!(request.third_party_consent);
}

#[gpui_kit::test]
fn the_review_discloses_third_party_sources(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    answer(
        cx,
        &view,
        5,
        vec![profile("default")],
        vec![node("a", None)],
    );
    view.update(cx, |v, cx| {
        v.nodes = vec!["a".into()];
        cx.notify()
    });
    frame(cx, window, |w, _| {
        w.find_by_label("https://github.com/Comfy-Org/ComfyUI-Manager");
        w.find_by_label("https://example.com/a.git");
    });
    view.update(cx, |v, cx| {
        v.nodes.clear();
        v.manager = false;
        cx.notify()
    });
    frame(cx, window, |w, _| {
        assert!(
            w.try_find_by_label("https://github.com/Comfy-Org/ComfyUI-Manager")
                .is_none()
        );
    });
    assert!(!request(cx, &view).third_party_consent);
}

#[gpui_kit::test]
fn start_waits_for_the_catalog(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    answer(cx, &view, 5, vec![profile("default")], vec![]);
    assert!(!next_disabled(cx, window));
    view.update(cx, |v, cx| {
        v.catalog = None;
        cx.notify()
    });
    assert!(next_disabled(cx, window));
}

#[gpui_kit::test]
fn incompatible_profiles_are_disabled_and_the_recommended_one_leads(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    let mut old = profile("old");
    old.recommended = false;
    old.enabled = false;
    old.reasons = vec![ReasonDto {
        code: "driver".into(),
        message: "The driver is too old".into(),
    }];
    let mut profiles = vec![old, profile("default")];
    profiles.sort_by_key(|p| !p.recommended);
    answer(cx, &view, 3, profiles, vec![]);
    frame(cx, window, |w, _| {
        assert_eq!(w.find("profile-old").disabled(), Some(true));
        assert_eq!(w.find("profile-default").checked(), Some(true));
        assert!(w.find("profile-default").bounds().top() < w.find("profile-old").bounds().top());
    });
}

#[gpui_kit::test]
fn a_cpu_profile_is_never_preselected(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    let mut cpu = profile("cpu");
    cpu.recommended = false;
    cpu.torch.cuda = "cpu".into();
    answer(cx, &view, 3, vec![cpu.clone()], vec![]);
    assert!(next_disabled(cx, window));
    frame(cx, window, |w, cx| w.click("profile-cpu", cx));
    assert!(!next_disabled(cx, window));
    assert!(steps::profile_summary(&cpu).contains(" · CPU · "));
}

#[gpui_kit::test]
fn accelerator_ticks_follow_the_chosen_profile(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    let accelerator = |id: &str| AcceleratorOptionDto {
        id: id.into(),
        name: id.into(),
        default_selected: true,
        provenance: "Authored".into(),
    };
    let mut first = profile("default");
    first.accelerators = vec![accelerator("fast")];
    let mut second = profile("other");
    second.recommended = false;
    second.accelerators = vec![accelerator("slow")];
    answer(cx, &view, 4, vec![first, second], vec![]);
    frame(cx, window, |w, cx| {
        assert_eq!(w.find("accelerator-fast").checked(), Some(true));
        w.click("accelerator-fast", cx);
    });
    // Going back and forth keeps an emptied selection.
    frame(cx, window, |w, cx| w.click("setup-back", cx));
    frame(cx, window, |w, cx| w.click("setup-next", cx));
    frame(cx, window, |w, _| {
        assert_eq!(w.find("accelerator-fast").checked(), Some(false));
    });
    frame(cx, window, |w, cx| w.click("setup-back", cx));
    frame(cx, window, |w, cx| w.click("profile-other", cx));
    frame(cx, window, |w, cx| w.click("setup-next", cx));
    frame(cx, window, |w, _| {
        assert_eq!(w.find("accelerator-slow").checked(), Some(true));
    });
}

#[gpui_kit::test]
fn an_existing_venv_needs_validation_and_consent_and_editing_drops_both(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    answer(cx, &view, 2, vec![profile("default")], vec![]);
    cx.update_window(window.into(), |_, w, cx| {
        view.update(cx, |v, cx| {
            v.choose_source("venv", w, cx);
            v.path.update(cx, |i, cx| i.replace_all("D:/venv", w, cx));
        })
    })
    .unwrap();
    assert!(next_disabled(cx, window));
    view.update(cx, |v, cx| {
        let source = v.python(cx);
        v.validated = Some((
            source,
            PythonValidationDto {
                target: Target::ExistingVenv,
                resolved_path: "D:/venv".into(),
                python_version: Some("3.13.1".into()),
                usable: true,
                checks: vec![],
            },
        ));
        v.probe.key = Some((status(cx).install_root, Some("D:/venv".into())));
        cx.notify()
    });
    assert!(next_disabled(cx, window));
    frame(cx, window, |w, cx| w.click("adopt-consent", cx));
    assert!(!next_disabled(cx, window));
    cx.update_window(window.into(), |_, w, cx| {
        view.update(cx, |v, cx| {
            v.path.update(cx, |i, cx| i.replace_all("D:/other", w, cx));
        })
    })
    .unwrap();
    assert!(next_disabled(cx, window));
    cx.read(|cx| assert!(!view.read(cx).adopt));
}

#[gpui_kit::test]
fn a_changed_root_must_be_saved_first(cx: &mut TestAppContext) {
    let (window, view) = wizard(cx, setup_status(), None);
    assert!(!next_disabled(cx, window));
    cx.update_window(window.into(), |_, w, cx| {
        view.update(cx, |v, cx| {
            v.root.update(cx, |i, cx| i.replace_all("  ", w, cx));
        })
    })
    .unwrap();
    assert!(next_disabled(cx, window));
    view.update(cx, |v, cx| {
        v.saved = true;
        cx.notify()
    });
    assert!(next_disabled(cx, window));
    frame(cx, window, |w, _| {
        w.find("setup-restart");
        assert_eq!(w.find("setup-browse-root").disabled(), Some(true));
    });
}
