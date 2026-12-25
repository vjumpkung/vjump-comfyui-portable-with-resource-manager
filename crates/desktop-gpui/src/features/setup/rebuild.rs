//! `rebuild-setup.tsx`: recreating a moved or broken app-owned environment. It must stay usable
//! without the hardware, profile or environment queries.

use super::*;

#[derive(Clone)]
pub struct RebuildSetupProps {
    pub refresh: Callback,
    pub render_curated_review: RenderCuratedReview,
}
pub struct RebuildSetup {
    props: RebuildSetupProps,
    reason: Option<RecoveryDto>,
    recorded: Option<EnvironmentSummaryDto>,
    run: Entity<Run>,
}
fn request(profile_id: String) -> SetupRequestDto {
    SetupRequestDto {
        mode: SetupModeDto::Rebuild,
        python_source: PythonSourceDto::Managed,
        profile_id,
        comfyui_ref: ComfyRefDto::KeepCurrent,
        install_manager: false,
        accelerators: vec![],
        curated_nodes: vec![],
        clean_cache: false,
        confirm_adopted_changes: false,
        allow_source_builds: false,
        third_party_consent: false,
    }
}
impl RebuildSetup {
    pub fn new(props: RebuildSetupProps, w: &mut Window, cx: &mut Context<Self>) -> Self {
        SetupStatusStore::acquire(cx);
        let s = status(cx);
        let id = s
            .run
            .filter(|r| r.mode == SetupModeDto::Rebuild && r.status != RunStatusDto::Succeeded)
            .map(|r| r.id);
        let run = Run::create(
            props.refresh.clone(),
            props.render_curated_review.clone(),
            None,
            id,
            w,
            cx,
        );
        Self {
            props,
            reason: s.recovery,
            recorded: s.active_env,
            run,
        }
    }

    fn rebuild(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(active) = status(cx).active_env {
            self.run.update(cx, |run, cx| {
                run.start(
                    SetupActionDto::New {
                        request: request(active.profile_id),
                    },
                    w,
                    cx,
                )
            })
        }
    }
}
impl Render for RebuildSetup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = status(cx);
        let run = self.run.read(cx);
        let existing = s
            .run
            .filter(|r| r.mode == SetupModeDto::Rebuild && Some(&r.id) == run.id.as_ref())
            .map(|r| r.status);
        let show = run.id.is_some();
        let restarting = show
            && (existing == Some(RunStatusDto::Succeeded)
                || run.finished == Some(RunOutcomeDto::Succeeded));
        let busy = run.pending
            || show
                && matches!(
                    existing,
                    None | Some(RunStatusDto::Registered | RunStatusDto::Running)
                );
        let recorded = self.recorded.as_ref().or(s.active_env.as_ref());
        let desc = match self.reason.as_ref().map(|r| r.code.as_str()) {
            Some("moved") => "setup.rebuild.moved",
            Some("interpreter_broken") => "setup.rebuild.interpreterBroken",
            _ => "setup.rebuild.restore",
        };
        let unavailable = || t(cx, "common.unavailable");
        let mono_small = |text: SharedString| mono_text(text).text_xs().line_height(px(16.));
        let terms = column()
            .child(term(
                t(cx, "setup.rebuild.currentRoot"),
                mono_small(s.install_root.clone().into()),
                cx,
            ))
            .child(term(
                t(cx, "setup.rebuild.recordedProfile"),
                value_text(recorded.map_or_else(unavailable, |e| {
                    tf(
                        cx,
                        "setup.rebuild.profileRevision",
                        &[
                            ("profile", TranslationValue::from(&e.profile_id)),
                            ("revision", TranslationValue::from(e.profile_revision)),
                        ],
                    )
                })),
                cx,
            ))
            .child(term(
                t(cx, "setup.rebuild.recordedPython"),
                mono_small(recorded.map_or_else(unavailable, |e| e.python_version.clone().into())),
                cx,
            ));
        let mut body = column()
            .gap_4()
            .children(self.reason.as_ref().map(|r| div().child(r.message.clone())))
            .child(terms);
        for key in [
            "setup.rebuild.preserveData",
            "setup.rebuild.replacementHint",
            "setup.rebuild.checkoutHint",
            "setup.rebuild.profileHint",
        ] {
            body = body.child(div().child(t(cx, key)))
        }
        if s.active_env.is_none() {
            body = body.child(
                Alert::destructive()
                    .title(t(cx, "setup.rebuild.unavailable"))
                    .description(t(cx, "setup.rebuild.unavailableHint")),
            )
        }
        if matches!(
            existing,
            Some(RunStatusDto::Failed | RunStatusDto::Interrupted)
        ) {
            body = body.child(div().child(t(cx, "setup.rebuild.retryHint")))
        }
        if let Some(e) = &run.error {
            body = body.child(notice("rebuild-error", e, cx))
        }
        if restarting {
            body = body.child(status_line(
                "rebuild-restarting",
                t(cx, "setup.rebuild.restarting"),
            ))
        }
        let disabled = s.active_env.is_none() || busy || restarting;
        let label = t(
            cx,
            if existing.is_some() {
                "setup.rebuild.startFresh"
            } else {
                "setup.mode.rebuild"
            },
        );
        let buttons = div()
            .flex()
            .flex_1()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("rebuild")
                    .label(label)
                    .disabled(disabled)
                    .on_click(cx.listener(|v, _, w, cx| v.rebuild(w, cx))),
            )
            .child(
                action(
                    "recheck",
                    t(cx, "app.recheckInstall"),
                    self.props.refresh.clone(),
                )
                .disabled(restarting),
            );
        column()
            .gap_6()
            .max_w(px(1024.))
            .mx_auto()
            .child(
                Card::new()
                    .title(t(cx, "setup.mode.rebuild"))
                    .description(t(cx, desc))
                    .child(body)
                    .footer(buttons),
            )
            .when(show && !restarting, |el| el.child(self.run.clone()))
    }
}
#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, WindowHandle, base::Root, test::TestWindowExt as _};

    use super::super::testing::*;
    use super::*;

    #[test]
    fn rebuild_keeps_checkout_without_granting_trust() {
        let r = request("recorded".into());
        assert_eq!(r.profile_id, "recorded");
        assert_eq!(r.python_source, PythonSourceDto::Managed);
        assert_eq!(r.comfyui_ref, ComfyRefDto::KeepCurrent);
        assert!(
            !r.third_party_consent
                && !r.allow_source_builds
                && !r.confirm_adopted_changes
                && !r.install_manager
        );
        assert!(r.curated_nodes.is_empty() && r.accelerators.is_empty());
    }

    fn view(cx: &mut TestAppContext, status: SetupStatusDto) -> WindowHandle<Root> {
        install(cx, status);
        let props = RebuildSetupProps {
            refresh: refresh(),
            render_curated_review: Rc::new(|_, _, _| div().into_any_element()),
        };
        open(cx, |w, cx| RebuildSetup::new(props, w, cx)).0
    }

    #[gpui_kit::test]
    fn rebuild_needs_a_recorded_environment(cx: &mut TestAppContext) {
        let window = view(cx, setup_status());
        frame(cx, window, |w, _| {
            assert_eq!(w.find("rebuild").disabled(), Some(true));
            assert_eq!(w.find("recheck").disabled(), None);
            assert!(w.try_find("retry").is_none());
        });
        let mut status = setup_status();
        status.active_env = Some(environment());
        replace(cx, status);
        frame(cx, window, |w, _| {
            assert_eq!(w.find("rebuild").disabled(), None);
        });
    }

    #[gpui_kit::test]
    fn an_unfinished_rebuild_shows_its_run(cx: &mut TestAppContext) {
        let mut run = run_snapshot(RunStatusDto::Running);
        run.mode = SetupModeDto::Rebuild;
        let mut status = setup_status();
        status.active_env = Some(environment());
        status.run = Some(run.clone());
        let window = view(cx, status.clone());
        frame(cx, window, |w, _| {
            assert_eq!(w.find("rebuild").disabled(), Some(true));
            w.find("abort");
        });
        run.status = RunStatusDto::Failed;
        status.run = Some(run);
        replace(cx, status);
        frame(cx, window, |w, _| {
            assert_eq!(w.find("rebuild").disabled(), None);
            w.find("retry");
        });
    }
}
