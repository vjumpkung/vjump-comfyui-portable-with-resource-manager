//! `review-dialog.tsx`: all consent for running custom node code. The session is keyed by
//! the reviewed plans, so consent never outlives them.

use gpui_kit::component::dialog::{DialogDescription, DialogFooter};
use gpui_kit::{AnyElement, App, FontWeight, SharedString, Window, div, prelude::*, px};
use presentation::ipc::node_dto::*;

use super::ReviewDialogProps;
use super::model::{registry_identity, source_label};
use crate::shared::{
    i18n::t,
    stores::Stores,
    theme::{MONO_FONT, PaletteExt as _, RADIUS_MD, RADIUS_XL},
    ui::{Alert, Button, Checkbox, FieldGroup, FieldSet, ScrollY as _, TypeRoles as _},
};

#[derive(Clone, Copy, Default)]
struct Consent {
    execute: bool,
    script: bool,
    warnings: bool,
    pins: bool,
    remember: bool,
    remember_script: bool,
}

fn namespace(source: &NodeSourceDto) -> bool {
    match source {
        NodeSourceDto::Git { repository, .. } => !repository.trim().is_empty(),
        NodeSourceDto::Registry {
            id,
            publisher: Some(p),
            repository: Some(r),
            ..
        } => [id, p, r].iter().all(|s| !s.trim().is_empty()),
        _ => false,
    }
}

impl Consent {
    fn initial(plan: &PlanReviewDto, skip: bool) -> Self {
        Self {
            execute: skip,
            script: skip && plan.has_install_py,
            warnings: skip && !plan.warnings.is_empty(),
            ..Default::default()
        }
    }
    fn decision(self, p: &PlanReviewDto, allow: bool) -> Option<CommitInput> {
        if !self.execute
            || (!p.warnings.is_empty() && !self.warnings)
            || (!p.protected_changes.is_empty() && !self.pins)
        {
            return None;
        }
        let remember_source = allow && namespace(&p.source) && self.remember;
        let run_install_py = p.has_install_py && self.script;
        Some(CommitInput {
            plan_id: p.id.clone(),
            binding: p.binding.clone(),
            execute_node_code: true,
            run_install_py,
            acknowledge_warnings: !p.warnings.is_empty() && self.warnings,
            remember_source,
            remember_install_py: remember_source && run_install_py && self.remember_script,
            confirmed_changes: p.protected_changes.clone(),
        })
    }
}

/// The review drawn in place, for the setup wizard. A dialog of this page draws
/// [`review_body`] under its own title instead.
pub fn review_dialog(props: ReviewDialogProps, window: &mut Window, cx: &mut App) -> AnyElement {
    let p = *cx.palette();
    let title = div()
        .text_base()
        .line_height(px(24.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(props.title.clone());
    div()
        .id("node-review")
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .max_w(px(672.))
        .max_h(window.viewport_size().height * 0.85)
        .rounded(RADIUS_XL)
        .border_1()
        .border_color(p.border)
        .bg(p.popover)
        .text_color(p.popover_foreground)
        .p_6()
        .child(title)
        .child(review_body(props, None, window, cx))
        .scroll_y()
        .into_any_element()
}

/// The source in the review: a Registry release names its whole trust namespace.
fn identity(source: &NodeSourceDto, cx: &App) -> String {
    match source {
        NodeSourceDto::Registry {
            id,
            version,
            publisher,
            repository,
        } => registry_identity(
            id,
            version,
            publisher.as_deref(),
            repository.as_deref(),
            &t(cx, "common.unknownValue"),
        ),
        _ => source_label(source, &t(cx, "customNodes.manualSource")),
    }
}

fn mono(text: String) -> impl IntoElement {
    div()
        .font_family(MONO_FONT)
        .text_xs()
        .line_height(px(16.))
        .child(text)
}

fn term(name: SharedString, cx: &App) -> gpui_kit::Div {
    div().flex().flex_col().min_w_0().child(
        div()
            .type_label()
            .text_color(cx.palette().muted_foreground)
            .child(name),
    )
}

/// Disclosure, notices, every plan with its consent, and the answers.
pub(super) fn review_body(
    props: ReviewDialogProps,
    notice: Option<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let identity_key = (
        props.allow_remember_source,
        props
            .plans
            .iter()
            .map(|p| (&p.id, &p.binding))
            .collect::<Vec<_>>(),
    );
    let state = window.use_keyed_state(
        SharedString::from(format!("node-review-{identity_key:?}")),
        cx,
        |_, _| vec![None::<Consent>; props.plans.len()],
    );
    let skip = Stores::global(cx)
        .settings
        .read(cx)
        .data()
        .is_some_and(|s| s.skip_security_confirmations);
    let palette = *cx.palette();
    let mut body = div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .min_w_0()
        .text_sm()
        .line_height(px(20.))
        .child(DialogDescription::new().child(t(cx, "customNodes.review.disclosure")))
        .children(notice);
    if let Some(notice) = props.notice {
        body = body.child(Alert::destructive().description(notice))
    }
    if skip {
        body = body.child(Alert::new().description(t(cx, "customNodes.review.securityPreTicked")))
    }
    let mut decisions = Vec::new();
    let mut plans = div().flex().flex_col().gap_6().min_w_0();
    for (i, p) in props.plans.iter().enumerate() {
        let value = state.read(cx)[i].unwrap_or_else(|| Consent::initial(p, skip));
        if let Some(input) = value.decision(p, props.allow_remember_source) {
            decisions.push(input)
        }

        let mut facts = div().flex().flex_col().gap_1().min_w_0();
        for (key, content) in [
            (
                "customNodes.review.resolvedSource",
                Some(identity(&p.source, cx)),
            ),
            (
                "customNodes.review.previousSource",
                p.prior_source.as_ref().map(|s| identity(s, cx)),
            ),
            (
                "customNodes.review.treeIdentity",
                Some(p.tree_digest.clone()),
            ),
            ("customNodes.review.artifactHash", p.artifact_digest.clone()),
            ("customNodes.review.scriptHash", p.hook_digest.clone()),
        ] {
            if let Some(content) = content {
                facts = facts.child(term(t(cx, key), cx).child(mono(content)));
            }
        }
        let has = t(
            cx,
            if p.has_requirements {
                "customNodes.review.includesRequirements"
            } else {
                "common.none"
            },
        );
        let mut requirements = term(t(cx, "customNodes.review.requirements"), cx).child(has);
        if !p.requirements.is_empty() {
            requirements = requirements.child(
                div()
                    .id(("requirements", i))
                    .mt_1()
                    .flex()
                    .flex_col()
                    .max_h(px(160.))
                    .rounded(RADIUS_MD)
                    .border_1()
                    .border_color(palette.border)
                    .p_2()
                    .children(
                        p.requirements
                            .iter()
                            .map(|line| div().flex_shrink_0().child(mono(line.clone()))),
                    )
                    .scroll_y(),
            );
        }
        let mut panel = FieldSet::new()
            .legend(p.name.clone())
            .child(facts.child(requirements));

        if !p.warnings.is_empty() {
            panel = panel.child(
                Alert::new()
                    .title(t(cx, "customNodes.review.warnings"))
                    .children(
                        p.warnings
                            .iter()
                            .map(|warning| div().child(warning.clone())),
                    ),
            )
        }
        if !p.protected_changes.is_empty() {
            let absent = t(cx, "customNodes.review.absent");
            let removed = t(cx, "customNodes.review.removed");
            panel = panel.child(
                Alert::destructive()
                    .title(t(cx, "customNodes.review.protectedChanges"))
                    .children(p.protected_changes.iter().map(|change| {
                        mono(format!(
                            "{}: {} → {}",
                            change.name,
                            change.from.as_deref().unwrap_or(&absent),
                            change.to.as_deref().unwrap_or(&removed)
                        ))
                    })),
            )
        }
        if p.trusted_source {
            panel = panel.child(div().child(t(cx, "customNodes.review.trustedSource")))
        }
        if p.trusted_install_py {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(palette.muted_foreground)
                    .child(t(cx, "customNodes.review.trustedScript")),
            )
        }

        let trust = props.allow_remember_source && namespace(&p.source);
        let check = |key: &'static str, field: fn(&mut Consent) -> &mut bool| {
            let state = state.clone();
            let mut current = value;
            Checkbox::new((key, i))
                .label(t(cx, key))
                .disabled(props.busy)
                .checked(*field(&mut current))
                .on_change(move |checked, _, _, cx| {
                    state.update(cx, |values, cx| {
                        let entry = values[i].get_or_insert(value);
                        *field(entry) = checked;
                        if !entry.script || !entry.remember {
                            entry.remember_script = false
                        }
                        cx.notify();
                    });
                })
        };
        let mut consent = FieldGroup::new()
            .child(check("customNodes.review.executeConsent", |c| {
                &mut c.execute
            }));
        if p.has_install_py {
            consent = consent.child(check("customNodes.review.scriptConsent", |c| &mut c.script))
        }
        if !p.warnings.is_empty() {
            consent = consent.child(check("customNodes.review.warningsConsent", |c| {
                &mut c.warnings
            }))
        }
        if !p.protected_changes.is_empty() {
            consent = consent.child(check("customNodes.review.pinsConsent", |c| &mut c.pins))
        }
        if trust {
            consent = consent.child(check("customNodes.review.rememberSource", |c| {
                &mut c.remember
            }))
        }
        if trust && value.script && value.remember {
            consent = consent.child(check("customNodes.review.rememberScript", |c| {
                &mut c.remember_script
            }))
        }
        plans = plans.child(panel.child(consent));
    }

    let mut footer = DialogFooter::new();
    if props.busy
        && let Some(cancel) = props.on_cancel
    {
        footer = footer.child(
            Button::new("cancel-review")
                .outline()
                .label(t(cx, "customNodes.review.requestCancel"))
                .on_click(move |_, w, cx| cancel(w, cx)),
        )
    }
    let ready = !decisions.is_empty() && decisions.len() == props.plans.len();
    let (on_close, on_commit) = (props.on_close, props.on_commit);
    body.child(plans)
        .child(
            footer
                .child(
                    Button::new("discard-review")
                        .outline()
                        .label(props.close_label)
                        .disabled(props.busy)
                        .on_click(move |_, w, cx| on_close(w, cx)),
                )
                .child(
                    Button::new("apply-review")
                        .label(if props.busy {
                            t(cx, "customNodes.review.applying")
                        } else {
                            props.commit_label
                        })
                        .disabled(props.busy || !ready)
                        .on_click(move |_, w, cx| on_commit(decisions.clone(), w, cx)),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use gpui_kit::{
        AnyWindowHandle, Context, ElementId, IntoElement, Render, TestAppContext, base::Root, size,
        test::TestWindowExt as _,
    };
    use presentation::ipc::env_dto::PinChangeDto;

    use super::*;
    fn plan() -> PlanReviewDto {
        PlanReviewDto {
            id: "a".into(),
            binding: "v1".into(),
            kind: OperationKindDto::Install,
            name: "node".into(),
            source: NodeSourceDto::Git {
                repository: "https://example.org/node".into(),
                branch: None,
                commit: "abc".into(),
            },
            prior_source: None,
            requirements: vec![],
            artifact_digest: None,
            tree_digest: "tree".into(),
            hook_digest: None,
            protected_changes: vec![PinChangeDto {
                name: "torch".into(),
                from: None,
                to: Some("2".into()),
            }],
            warnings: vec!["warning".into()],
            trusted_source: true,
            trusted_install_py: true,
            has_requirements: false,
            has_install_py: true,
        }
    }
    struct Harness {
        plan: PlanReviewDto,
        commits: Rc<RefCell<Vec<CommitInput>>>,
    }

    impl Render for Harness {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let commits = self.commits.clone();
            let props = ReviewDialogProps {
                title: "Review".into(),
                commit_label: "Apply".into(),
                close_label: "Discard".into(),
                allow_remember_source: true,
                plans: vec![self.plan.clone()],
                busy: false,
                on_commit: Rc::new(move |items, _, _| commits.borrow_mut().extend(items)),
                on_close: Rc::new(|_, _| {}),
                on_cancel: None,
                notice: None,
            };
            div().size_full().child(review_dialog(props, window, cx))
        }
    }

    #[gpui_kit::test]
    fn consent_starts_unticked_and_does_not_survive_a_new_binding(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::init(cx);
            Stores::install(cx);
        });
        let commits = Rc::new(RefCell::new(Vec::new()));
        let mut fixture = plan();
        fixture.protected_changes = Vec::new();
        fixture.warnings = Vec::new();
        let recorded = commits.clone();
        let mut harness = None;
        let window = cx.open_window(size(px(900.), px(900.)), |window, cx| {
            let view = cx.new(|_| Harness {
                plan: fixture,
                commits: recorded,
            });
            harness = Some(view.clone());
            Root::new(view, window, cx)
        });
        let harness = harness.unwrap();
        let window: AnyWindowHandle = window.into();
        let click = |cx: &mut TestAppContext, id: ElementId| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click(id, cx);
            })
            .unwrap();
        };
        let execute = || ElementId::from(("customNodes.review.executeConsent", 0_usize));

        click(cx, "apply-review".into());
        assert!(commits.borrow().is_empty());

        click(cx, execute());
        click(cx, "apply-review".into());
        {
            let sent = commits.borrow();
            assert_eq!(sent.len(), 1);
            assert!(sent[0].execute_node_code && !sent[0].run_install_py);
            assert!(!sent[0].remember_source && !sent[0].remember_install_py);
        }

        harness.update(cx, |harness, cx| {
            harness.plan.binding = "v2".into();
            cx.notify();
        });
        cx.run_until_parked();
        click(cx, "apply-review".into());
        assert_eq!(commits.borrow().len(), 1);
    }

    #[test]
    fn skip_never_approves_pins() {
        let p = plan();
        let mut c = Consent::initial(&p, true);
        assert!(c.decision(&p, true).is_none());
        c.pins = true;
        let d = c.decision(&p, true).unwrap();
        assert_eq!(d.confirmed_changes, p.protected_changes);
        assert_eq!(d.binding, p.binding);
        assert!(d.run_install_py && d.acknowledge_warnings && !d.remember_source);
    }
    #[test]
    fn trust_is_optional_and_scoped() {
        let mut p = plan();
        let mut c = Consent {
            remember: true,
            remember_script: true,
            pins: true,
            ..Default::default()
        };
        assert!(c.decision(&p, true).is_none());
        c.execute = true;
        assert!(c.decision(&p, true).is_none());
        c.warnings = true;
        assert!(!c.decision(&p, true).unwrap().remember_install_py);
        c.script = true;
        assert!(c.decision(&p, true).unwrap().remember_install_py);
        assert!(!c.decision(&p, false).unwrap().remember_source);
        p.source = NodeSourceDto::Registry {
            id: "id".into(),
            publisher: None,
            repository: Some("repo".into()),
            version: "1".into(),
        };
        assert!(!c.decision(&p, true).unwrap().remember_source);
    }
}
