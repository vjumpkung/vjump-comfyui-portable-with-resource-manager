//! `run-progress.test.tsx`, driven through the rendered run view.

use std::cell::RefCell;

use gpui_kit::{TestAppContext, WindowHandle, base::Root, test::TestWindowExt as _};
use presentation::ipc::node_dto::{NodeSourceDto, OperationKindDto};

use super::super::testing::*;
use super::*;

type Review = Rc<RefCell<Option<CuratedReviewProps>>>;

fn view(cx: &mut TestAppContext, run: RunSnapshotDto) -> (WindowHandle<Root>, Entity<Run>, Review) {
    let mut status = setup_status();
    let id = run.id.clone();
    status.run = Some(run);
    install(cx, status);
    let review = Review::default();
    let shown = review.clone();
    let render: RenderCuratedReview = Rc::new(move |props, _, _| {
        *shown.borrow_mut() = Some(props);
        div().into_any_element()
    });
    let mut run = None;
    let (window, _) = open(cx, |w, cx| {
        run = Some(Run::create(
            refresh(),
            render,
            Some(refresh()),
            Some(id),
            w,
            cx,
        ));
        Host(run.clone().expect("created above"))
    });
    (window, run.expect("the view created the run"), review)
}

struct Host(Entity<Run>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

fn show(cx: &mut TestAppContext, run: RunSnapshotDto) {
    let mut status = setup_status();
    status.run = Some(run);
    replace(cx, status);
}

#[gpui_kit::test]
fn retry_needs_consent_for_exactly_this_commit(cx: &mut TestAppContext) {
    let mut run = run_snapshot(RunStatusDto::Failed);
    run.failure = Some(failure(Some('a')));
    let (window, _, _) = view(cx, run.clone());
    frame(cx, window, |w, cx| {
        assert_eq!(w.find("retry").disabled(), Some(true));
        assert_eq!(w.find("manager-consent").checked(), Some(false));
        w.click("manager-consent", cx);
    });
    frame(cx, window, |w, _| {
        assert_eq!(w.find("retry").disabled(), None);
    });
    run.failure = Some(failure(Some('b')));
    show(cx, run);
    frame(cx, window, |w, _| {
        assert_eq!(w.find("retry").disabled(), Some(true));
        assert_eq!(w.find("manager-consent").checked(), Some(false));
    });
}

#[gpui_kit::test]
fn only_a_failed_optional_step_can_be_skipped(cx: &mut TestAppContext) {
    let mut run = run_snapshot(RunStatusDto::Failed);
    run.failure = Some(failure(None));
    let (window, _, _) = view(cx, run.clone());
    frame(cx, window, |w, _| {
        w.find("skip");
        w.find("abort");
        w.find("done");
    });
    run.steps[0].policy = StepPolicyDto::Required;
    show(cx, run.clone());
    frame(cx, window, |w, _| assert!(w.try_find("skip").is_none()));
    run.steps[0].policy = StepPolicyDto::Optional;
    run.failure.as_mut().expect("set above").can_skip = false;
    show(cx, run);
    frame(cx, window, |w, _| assert!(w.try_find("skip").is_none()));
}

fn plan() -> PlanReviewDto {
    PlanReviewDto {
        id: "plan".into(),
        binding: "binding".into(),
        kind: OperationKindDto::Install,
        name: "test".into(),
        source: NodeSourceDto::Manual,
        prior_source: None,
        requirements: vec![],
        artifact_digest: None,
        tree_digest: String::new(),
        hook_digest: None,
        protected_changes: vec![],
        warnings: vec![],
        trusted_source: false,
        trusted_install_py: false,
        has_requirements: false,
        has_install_py: false,
    }
}

#[gpui_kit::test]
fn live_reviews_gate_retry_until_approved(cx: &mut TestAppContext) {
    let mut run = run_snapshot(RunStatusDto::Failed);
    run.curated_reviews = vec![plan()];
    let (window, entity, review) = view(cx, run);
    frame(cx, window, |w, _| {
        assert_eq!(w.find("retry").disabled(), Some(true));
        w.find("review-plans");
    });
    let props = review.borrow().clone().expect("the review opened");
    let mut item = CommitInput {
        plan_id: "plan".into(),
        binding: "stale".into(),
        execute_node_code: true,
        run_install_py: true,
        acknowledge_warnings: true,
        remember_source: true,
        remember_install_py: true,
        confirmed_changes: vec![],
    };
    cx.update_window(window.into(), |_, w, cx| {
        (props.on_commit)(vec![item.clone()], w, cx)
    })
    .unwrap();
    cx.read(|cx| assert!(entity.read(cx).decisions.is_none()));
    item.binding = "binding".into();
    cx.update_window(window.into(), |_, w, cx| {
        (props.on_commit)(vec![item], w, cx)
    })
    .unwrap();
    cx.read(|cx| {
        let decisions = entity.read(cx).decisions.as_ref().expect("approved");
        assert!(!decisions[0].run_install_py && !decisions[0].remember_source);
    });
}

#[gpui_kit::test]
fn a_succeeded_first_run_announces_the_restart(cx: &mut TestAppContext) {
    let mut run = run_snapshot(RunStatusDto::Succeeded);
    let (window, _, _) = view(cx, run.clone());
    frame(cx, window, |w, _| {
        w.find("setup-run-verified");
        w.find("setup-run-restarting");
        assert!(w.try_find("abort").is_none() && w.try_find("retry").is_none());
    });
    run.mode = SetupModeDto::Repair;
    show(cx, run);
    frame(cx, window, |w, _| {
        assert!(w.try_find("setup-run-restarting").is_none())
    });
}

#[gpui_kit::test]
fn a_cancelled_run_explains_itself_and_a_requested_cancel_waits(cx: &mut TestAppContext) {
    let mut run = run_snapshot(RunStatusDto::Running);
    run.cancel_requested = true;
    let (window, _, _) = view(cx, run.clone());
    frame(cx, window, |w, _| {
        assert_eq!(w.find("abort").disabled(), Some(true));
        assert!(w.try_find("done").is_none());
    });
    run.status = RunStatusDto::Cancelled;
    show(cx, run);
    frame(cx, window, |w, _| {
        w.find("setup-run-cancelled");
        assert!(w.try_find("abort").is_none());
    });
}

#[gpui_kit::test]
fn another_run_in_the_status_shows_loading(cx: &mut TestAppContext) {
    let (window, _, _) = view(cx, run_snapshot(RunStatusDto::Running));
    let mut other = run_snapshot(RunStatusDto::Running);
    other.id = "run-2".into();
    show(cx, other);
    frame(cx, window, |w, _| {
        w.find("setup-run-loading");
        assert!(w.try_find("abort").is_none());
    });
}
