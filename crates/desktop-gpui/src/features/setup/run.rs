//! `use-setup-run.ts` and the rules of `run-progress.tsx`: one setup run, its events and the
//! actions on it.

use super::*;

mod view;
#[cfg(test)]
mod view_tests;

pub(super) struct Run {
    pub id: Option<String>,
    pub pending: bool,
    /// The last start, retry or skip that the backend refused.
    pub error: Option<IpcError>,
    cancel_error: Option<IpcError>,
    pub finished: Option<RunOutcomeDto>,
    refresh: Callback,
    review: RenderCuratedReview,
    done: Option<Callback>,
    cancelling: bool,
    cancelled: bool,
    epoch: u64,
    consent: Option<(String, String, String)>,
    reviews: Option<(String, Vec<(String, String)>)>,
    closed: bool,
    decisions: Option<Vec<CommitInput>>,
    log: Entity<LogView>,
    lines: Vec<String>,
    total: u64,
    dirty: bool,
    /// Run, step, downloaded bytes and their total.
    progress: Option<(String, String, f64, Option<f64>)>,
}

fn can_skip(run: &RunSnapshotDto) -> bool {
    run.status == RunStatusDto::Failed
        && run.failure.as_ref().is_some_and(|f| {
            f.can_skip
                && run.steps.iter().any(|s| {
                    s.step == f.step
                        && s.policy == StepPolicyDto::Optional
                        && s.status == StepStatusDto::Failed
                })
        })
}
fn consent_key(run: &RunSnapshotDto) -> Option<(String, String, String)> {
    run.failure
        .as_ref()?
        .consent
        .as_ref()
        .map(|c| (run.id.clone(), c.source.clone(), c.commit.clone()))
}
fn approved_items(
    plans: &[PlanReviewDto],
    mut items: Vec<CommitInput>,
) -> Option<Vec<CommitInput>> {
    if plans.len() != items.len() {
        return None;
    }
    for (p, i) in plans.iter().zip(&mut items) {
        if p.id != i.plan_id
            || p.binding != i.binding
            || !i.execute_node_code
            || (!p.warnings.is_empty() && !i.acknowledge_warnings)
        {
            return None;
        }
        i.run_install_py = false;
        i.remember_source = false;
        i.remember_install_py = false;
    }
    Some(items)
}
impl Run {
    pub fn create<V: 'static>(
        refresh: Callback,
        review: RenderCuratedReview,
        done: Option<Callback>,
        id: Option<String>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Entity<Self> {
        let log = cx.new(|cx| LogView::lines(window, cx));
        let entity = cx.new(|cx| {
            SetupStatusStore::acquire(cx);
            Self {
                id,
                pending: false,
                error: None,
                cancel_error: None,
                finished: None,
                refresh,
                review,
                done,
                cancelling: false,
                cancelled: false,
                epoch: 0,
                consent: None,
                reviews: None,
                closed: false,
                decisions: None,
                log,
                lines: vec![],
                total: 0,
                dirty: false,
                progress: None,
            }
        });
        cx.observe(&entity, |_, _, cx| cx.notify()).detach();
        entity
    }
    pub fn start(&mut self, action: SetupActionDto, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        self.pending = true;
        self.cancelled = false;
        self.error = None;
        self.cancel_error = None;
        self.finished = None;
        self.progress = None;
        self.epoch += 1;
        let epoch = self.epoch;
        let (sink, mut events) = channel_sink();
        let task = Backend::call(cx, move |s| async move {
            env::setup_run(&s, action, sink).await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |v, w, cx| {
                v.pending = false;
                match result {
                    Ok(start) => v.id = Some(start.run_id),
                    Err(e) => v.error = Some(e),
                }
                (v.refresh)(w, cx);
                cx.notify();
            });
            while let Some(event) = events.recv().await {
                if this
                    .update_in(cx, |v, w, cx| {
                        if epoch != v.epoch {
                            return;
                        }
                        match event {
                            SetupEventDto::Log { step, line, .. } => {
                                v.total += 1;
                                if v.lines.len() == 500 {
                                    v.lines.remove(0);
                                }
                                v.lines.push(format!("[{step}] {line}"));
                                v.dirty = true;
                            }
                            SetupEventDto::Progress {
                                run_id,
                                step,
                                done_bytes,
                                total_bytes,
                            } => v.progress = Some((run_id, step, done_bytes, total_bytes)),
                            other => {
                                if let SetupEventDto::Finished { outcome, .. } = other {
                                    v.finished = Some(outcome)
                                }
                                (v.refresh)(w, cx);
                            }
                        }
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.notify()
    }
    fn cancel(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.id.as_ref() != Some(&id) {
            return;
        }
        self.pending = true;
        self.cancelling = true;
        self.cancelled = false;
        self.cancel_error = None;
        let task = Backend::call(cx, move |s| async move { env::setup_cancel(&s, id).await });
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |v, w, cx| {
                v.pending = false;
                v.cancelling = false;
                v.cancelled = result.is_ok();
                v.cancel_error = result.err();
                (v.refresh)(w, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify()
    }
    /// Forgets the run being shown.
    pub fn reset(&mut self) {
        self.id = None;
        self.error = None;
    }
    fn retry(
        &mut self,
        snapshot: &RunSnapshotDto,
        items: Vec<CommitInput>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = status(cx).run else {
            return;
        };
        if self.pending
            || self.id.as_ref() != Some(&current.id)
            || snapshot.id != current.id
            || snapshot.curated_reviews != current.curated_reviews
            || consent_key(snapshot) != consent_key(&current)
            || !matches!(
                current.status,
                RunStatusDto::Failed | RunStatusDto::Interrupted
            )
        {
            return;
        }
        let key = consent_key(&current);
        if key.is_some() && key != self.consent {
            return;
        }
        let Some(items) = approved_items(&current.curated_reviews, items) else {
            return;
        };
        self.decisions = Some(items.clone());
        self.start(
            SetupActionDto::Retry {
                run_id: current.id,
                manager_consent: key.map(|k| k.2),
                curated_decisions: items,
            },
            w,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presentation::ipc::node_dto::{NodeSourceDto, OperationKindDto};

    #[test]
    fn retry_requires_current_binding_and_acknowledgement_and_drops_persistent_trust() {
        let plans = [PlanReviewDto {
            id: "plan".into(),
            binding: "new".into(),
            kind: OperationKindDto::Install,
            name: "test".into(),
            source: NodeSourceDto::Manual,
            prior_source: None,
            requirements: vec![],
            artifact_digest: None,
            tree_digest: String::new(),
            hook_digest: None,
            protected_changes: vec![],
            warnings: vec!["warning".into()],
            trusted_source: false,
            trusted_install_py: false,
            has_requirements: false,
            has_install_py: true,
        }];
        let mut item = CommitInput {
            plan_id: "plan".into(),
            binding: "old".into(),
            execute_node_code: true,
            run_install_py: true,
            acknowledge_warnings: true,
            remember_source: true,
            remember_install_py: true,
            confirmed_changes: vec![],
        };
        assert!(approved_items(&plans, vec![]).is_none());
        assert!(approved_items(&plans, vec![item.clone()]).is_none());
        item.binding = "new".into();
        item.acknowledge_warnings = false;
        assert!(approved_items(&plans, vec![item.clone()]).is_none());
        item.acknowledge_warnings = true;
        item.execute_node_code = false;
        assert!(approved_items(&plans, vec![item.clone()]).is_none());
        item.execute_node_code = true;
        let items = approved_items(&plans, vec![item]).unwrap();
        assert!(
            !items[0].run_install_py && !items[0].remember_install_py && !items[0].remember_source
        );
    }
    #[test]
    fn only_matching_optional_failed_steps_can_be_skipped() {
        let mut run = RunSnapshotDto {
            id: "run".into(),
            mode: SetupModeDto::FirstRun,
            status: RunStatusDto::Failed,
            profile_id: String::new(),
            target_env_id: String::new(),
            steps: vec![StepDto {
                step: "manager".into(),
                number: 1,
                label: String::new(),
                policy: StepPolicyDto::Optional,
                status: StepStatusDto::Failed,
                attempts: 1,
                message: None,
            }],
            failure: Some(StepFailureDto {
                step: "manager".into(),
                kind: FailureKindDto::Failed,
                message: String::new(),
                command: None,
                exit_code: None,
                tail: vec![],
                consent: None,
                can_skip: true,
            }),
            cancel_requested: false,
            activation_phase: String::new(),
            curated: vec![],
            curated_reviews: vec![],
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert!(can_skip(&run));
        run.steps[0].policy = StepPolicyDto::Required;
        assert!(!can_skip(&run));
        run.steps[0].policy = StepPolicyDto::Optional;
        run.steps[0].status = StepStatusDto::Pending;
        assert!(!can_skip(&run));
        run.steps[0].status = StepStatusDto::Failed;
        run.steps[0].step = "other".into();
        assert!(!can_skip(&run));
    }
}
