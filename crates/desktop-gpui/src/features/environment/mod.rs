use crate::shared::{
    backend::Backend,
    callbacks::{Callback, Callback1},
    format::wrap_anywhere,
    i18n::{t, tf},
    stores::SetupStatusStore,
    theme::{MONO_FONT, PaletteExt as _},
    ui::*,
};
use gpui_kit::component::{WindowExt as _, dialog::DialogFooter};
use gpui_kit::{
    App, Context, Div, Entity, FontWeight, SharedString, Window, base::Button as BaseButton, div,
    prelude::*, px,
};
use presentation::{
    commands::env,
    ipc::{env_dto::*, error::IpcError},
};
use std::rc::Rc;

#[derive(Clone)]
pub struct EnvironmentPageProps {
    pub on_setup: Callback1<SetupModeDto>,
    pub on_resume: Callback,
}

type Input = Entity<InputState>;
pub struct EnvironmentPage {
    props: EnvironmentPageProps,
    status: Entity<SetupStatusStore>,
    active: Option<String>,
    generation: u64,
    info: Option<EnvironmentInfoDto>,
    info_error: Option<IpcError>,
    packages: Option<Vec<PackageDto>>,
    packages_error: Option<IpcError>,
    expanded: bool,
    search: Input,
    page: usize,
    delete: Input,
    deleted: Option<Result<(), IpcError>>,
    spec: Input,
    kind: PipOperationKindDto,
    pending: bool,
    applied: Option<Result<EnvStateDto, IpcError>>,
    attempted: Option<String>,
    approved: bool,
}
fn valid_delete(id: &str, active: Option<&str>, busy: bool) -> bool {
    !busy
        && Some(id) != active
        && !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn state_key(state: EnvStateDto) -> &'static str {
    match state {
        EnvStateDto::Provisioning => "provisioning",
        EnvStateDto::Verified => "verified",
        EnvStateDto::Failed => "failed",
        EnvStateDto::RepairRequired => "repair_required",
    }
}
fn column(gap: f32) -> Div {
    div().flex().flex_col().gap(px(gap)).min_w_0()
}
fn row() -> Div {
    div().flex().items_center().flex_wrap().gap_2()
}
fn mono(s: impl Into<SharedString>) -> Div {
    div()
        .font_family(MONO_FONT)
        .text_xs()
        .line_height(px(16.))
        .child(s.into())
}
/// A muted `dt` above its value.
fn term(label: SharedString, value: impl IntoElement, cx: &App) -> Div {
    column(0.)
        .child(
            div()
                .type_label()
                .text_color(cx.palette().muted_foreground)
                .child(label),
        )
        .child(value)
}
/// A card title with a status badge beside it.
fn header(title: SharedString, badge: StatusBadge, description: String, cx: &App) -> Div {
    column(4.)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(20.))
                .line_height(px(28.))
                .font_weight(FontWeight::BOLD)
                .child(title)
                .child(badge),
        )
        .child(
            div()
                .text_color(cx.palette().muted_foreground)
                .child(description),
        )
}
fn active_id(s: &SetupStatusStore) -> Option<&str> {
    s.data()?.active_env.as_ref().map(|e| e.id.as_str())
}

impl EnvironmentPage {
    pub fn new(props: EnvironmentPageProps, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let status = SetupStatusStore::acquire(cx);
        let search = cx.new(|cx| InputState::new(w, cx));
        let delete = cx.new(|cx| InputState::new(w, cx).placeholder("env-…"));
        let spec = cx.new(|cx| {
            InputState::new(w, cx).placeholder(changes::placeholder(PipOperationKindDto::Install))
        });
        cx.subscribe(&search, |this, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                this.page = 0;
                cx.notify()
            }
        })
        .detach();
        cx.subscribe(&delete, |this, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                this.deleted = None;
                cx.notify()
            }
        })
        .detach();
        cx.subscribe(&spec, |this, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                this.applied = None;
                cx.notify()
            }
        })
        .detach();
        cx.observe_in(&status, w, |this, s, w, cx| {
            if active_id(s.read(cx)) != this.active.as_deref() {
                this.spec.update(cx, |i, cx| {
                    i.set_value("", w, cx);
                    i.set_placeholder(changes::placeholder(PipOperationKindDto::Install), w, cx)
                });
                this.kind = PipOperationKindDto::Install;
                this.applied = None;
                this.page = 0;
                this.expanded = false;
                this.reload(false, cx);
            }
        })
        .detach();
        let mut page = Self {
            props,
            status,
            active: None,
            generation: 0,
            info: None,
            info_error: None,
            packages: None,
            packages_error: None,
            expanded: false,
            search,
            page: 0,
            delete,
            deleted: None,
            spec,
            kind: PipOperationKindDto::Install,
            pending: false,
            applied: None,
            attempted: None,
            approved: false,
        };
        page.reload(false, cx);
        page
    }
    fn busy(&self, cx: &App) -> bool {
        self.pending
            || self
                .status
                .read(cx)
                .data()
                .is_none_or(|s| s.phase == SetupPhaseDto::RunInProgress)
    }
    /// `keep` leaves the shown data up until the new answer arrives, as a refetch does.
    fn reload(&mut self, keep: bool, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.active = active_id(self.status.read(cx)).map(str::to_owned);
        if !keep {
            self.info = None;
            self.info_error = None;
            self.packages = None;
            self.packages_error = None;
        }
        cx.notify();
        if self.active.is_none() {
            return;
        }
        let info = Backend::call(cx, |s| async move { env::env_info(&s).await });
        let packages = Backend::call(cx, |s| async move { env::env_packages(&s).await });
        cx.spawn(async move |this, cx| {
            let result = info.await;
            let _ = this.update(cx, |this, cx| {
                if generation == this.generation {
                    match result {
                        Ok(info) => {
                            this.info = Some(info);
                            this.info_error = None
                        }
                        Err(e) => this.info_error = Some(e),
                    }
                    cx.notify()
                }
            });
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let result = packages.await;
            let _ = this.update(cx, |this, cx| {
                if generation == this.generation {
                    match result {
                        Ok(packages) => {
                            this.packages = Some(packages);
                            this.packages_error = None
                        }
                        Err(e) => this.packages_error = Some(e),
                    }
                    cx.notify()
                }
            });
        })
        .detach();
    }
    fn retry(&self, id: &'static str, e: &IpcError, cx: &Context<Self>) -> ErrorNotice {
        let weak = cx.weak_entity();
        ErrorNotice::new(id, error_message(cx, e)).on_retry(move |_, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.status.update(cx, |s, cx| s.refresh(cx));
                this.reload(true, cx)
            });
        })
    }
    fn selected(
        &self,
        e: &EnvironmentSummaryDto,
        info: Option<&EnvironmentInfoDto>,
        repair: bool,
        cx: &Context<Self>,
    ) -> Card {
        let unknown = t(cx, "common.unknownValue").to_string();
        let value = |v: Option<&String>| v.cloned().unwrap_or_else(|| unknown.clone());
        let owner = t(
            cx,
            if e.ownership == OwnershipDto::AppOwned {
                "environment.appOwned"
            } else {
                "environment.adopted"
            },
        );
        let source = t(
            cx,
            match e.source {
                PythonSourceKindDto::Managed => "environment.source.managed",
                PythonSourceKindDto::CustomVenv => "environment.source.customVenv",
                PythonSourceKindDto::CustomInterpreter => "environment.source.customInterpreter",
            },
        );
        let profile = info
            .and_then(|i| i.profile_label.as_ref())
            .unwrap_or(&e.profile_id);
        let code = |v: String| div().font_family(MONO_FONT).child(v);
        let wrapping = |v: String| div().font_family(MONO_FONT).child(wrap_anywhere(&v));
        let grid = div()
            .grid()
            .grid_cols(2)
            .gap_3()
            .line_height(px(21.))
            .child(term("Python".into(), code(e.python_version.clone()), cx))
            .child(term(
                t(cx, "environment.path"),
                wrapping(e.path.clone()),
                cx,
            ))
            .child(term(
                t(cx, "environment.profile"),
                div().child(tf(
                    cx,
                    "environment.profileRevision",
                    &[
                        ("profile", profile.into()),
                        ("revision", e.profile_revision.into()),
                    ],
                )),
                cx,
            ))
            .child(term(
                "Torch / CUDA".into(),
                code(format!(
                    "{} / {}",
                    value(info.and_then(|i| i.torch_version.as_ref())),
                    value(info.and_then(|i| i.cuda_variant.as_ref()))
                )),
                cx,
            ))
            .child(term(
                "Triton".into(),
                code(value(info.and_then(|i| i.triton_version.as_ref()))),
                cx,
            ))
            .child(term(
                t(cx, "environment.acceleratorsReported"),
                div().child(
                    info.map(|i| {
                        if i.accelerators.is_empty() {
                            t(cx, "environment.noneReported").to_string()
                        } else {
                            i.accelerators.join(", ")
                        }
                    })
                    .unwrap_or_else(|| unknown.clone()),
                ),
                cx,
            ))
            .child(term(
                t(cx, "environment.comfyReference"),
                wrapping(value(info.and_then(|i| i.comfyui_reference.as_ref()))),
                cx,
            ))
            .child(term(
                t(cx, "environment.comfyCommit"),
                wrapping(value(info.and_then(|i| i.comfyui_commit.as_ref()))),
                cx,
            ));
        let summary = t(cx, "environment.verification");
        let mut details = column(0.).child(
            BaseButton::new("pins")
                .accessibility_label(summary.clone())
                .self_start()
                .flex()
                .items_center()
                .gap(px(6.))
                .line_height(px(21.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.expanded = !this.expanded;
                    cx.notify()
                }))
                .child(
                    div()
                        .text_size(px(10.))
                        .child(if self.expanded { "▼" } else { "▶" }),
                )
                .child(summary),
        );
        if self.expanded {
            details = details
                .children(
                    e.pins
                        .iter()
                        .map(|p| mono(format!("{}=={}", p.name, p.version))),
                )
                .child(
                    mono(wrap_anywhere(&e.verification.clone().unwrap_or_else(
                        || t(cx, "environment.noVerification").to_string(),
                    )))
                    .id("verification")
                    .max_h(px(256.))
                    .scroll_y(),
                )
        }
        Card::new()
            .header(header(
                t(cx, "environment.selected"),
                StatusBadge::new(if repair {
                    "repair_required"
                } else {
                    state_key(e.state)
                }),
                format!("{} · {owner} · {source}", e.id),
                cx,
            ))
            .child(grid)
            .child(details)
            .child(
                Button::new("env-refresh")
                    .outline()
                    .icon(Lucide::RefreshCw)
                    .label(t(cx, "environment.refresh"))
                    .self_start()
                    .on_click(cx.listener(|this, _, _, cx| this.reload(true, cx))),
            )
    }
    fn accelerators(info: &EnvironmentInfoDto, cx: &App) -> Card {
        let card = Card::new()
            .title(t(cx, "environment.accelerators.title"))
            .description(t(cx, "environment.accelerators.hint"));
        if info.components.accelerators.is_empty() {
            return card.child(
                EmptyState::new(t(cx, "environment.accelerators.empty"))
                    .description(t(cx, "environment.accelerators.emptyHint")),
            );
        }
        card.child(
            column(16.).children(info.components.accelerators.iter().map(|a| {
                let selected = t(
                    cx,
                    if a.selected {
                        "common.yes"
                    } else {
                        "common.no"
                    },
                );
                let status = t(
                    cx,
                    match a.status {
                        ComponentStatusDto::Installed => "status.installed",
                        ComponentStatusDto::Failed => "status.failed",
                        ComponentStatusDto::Skipped => "status.skipped",
                    },
                );
                let import = t(
                    cx,
                    match a.importable {
                        Some(true) => "common.passed",
                        Some(false) => "common.failed",
                        None => "environment.accelerators.untested",
                    },
                );
                column(8.)
                    .child(div().font_family(MONO_FONT).child(wrap_anywhere(&a.id)))
                    .child(
                        div()
                            .grid()
                            .grid_cols(3)
                            .gap_2()
                            .child(term(t(cx, "common.selected"), div().child(selected), cx))
                            .child(term(
                                t(cx, "environment.accelerators.installStatus"),
                                div().child(status),
                                cx,
                            ))
                            .child(term(
                                t(cx, "environment.accelerators.importResult"),
                                div().child(import),
                                cx,
                            )),
                    )
                    .children(a.message.clone())
            })),
        )
    }
    fn packages(&self, cx: &Context<Self>) -> Card {
        let label = t(cx, "environment.packages.search");
        let mut card = Card::new()
            .title(t(cx, "environment.packages.title"))
            .description(t(cx, "environment.packages.hint"))
            .child(
                Field::new()
                    .label(label.clone())
                    .child(TextInput::new(&self.search).accessibility_label(label)),
            );
        if self.packages.is_none() && self.packages_error.is_none() && self.active.is_some() {
            card = card.child(skeleton("packages-loading").h(px(160.)).w_full())
        }
        if let Some(e) = &self.packages_error {
            card = card.child(self.retry("packages-error", e, cx))
        }
        let Some(items) = &self.packages else {
            return card;
        };
        let q = self.search.read(cx).value().to_lowercase();
        let filtered = items
            .iter()
            .filter(|p| {
                q.is_empty()
                    || format!("{} {}", p.name, p.version)
                        .to_lowercase()
                        .contains(&q)
            })
            .collect::<Vec<_>>();
        let pages = filtered.len().div_ceil(100).max(1);
        let page = self.page.min(pages - 1);
        let cols: Rc<[Column]> = Rc::from([
            Column::new(t(cx, "environment.packages.package")).grow(2.),
            Column::new(t(cx, "common.version")),
        ]);
        // A long name or version wraps inside its column; it is never cut off.
        let cell = |text: &str| {
            div()
                .min_w_0()
                .whitespace_normal()
                .font_family(MONO_FONT)
                .child(wrap_anywhere(text))
        };
        card = card.child(Table::new("packages", &cols).rows(
            filtered.iter().skip(page * 100).take(100).map(|p| {
                TableRow::new(SharedString::from(format!("pkg-{}", p.name)), &cols)
                    .cell(cell(&p.name))
                    .cell(cell(&p.version))
            }),
        ));
        if filtered.is_empty() {
            card = card.child(t(cx, "environment.packages.noMatch"))
        }
        card.child(
            row()
                .child(
                    Button::new("prev")
                        .sm()
                        .outline()
                        .label(t(cx, "common.previous"))
                        .disabled(page == 0)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.page = page.saturating_sub(1);
                            cx.notify()
                        })),
                )
                .child(tf(
                    cx,
                    "environment.packages.pagination",
                    &[
                        ("count", filtered.len().into()),
                        ("page", (page + 1).into()),
                        ("pages", pages.into()),
                    ],
                ))
                .child(
                    Button::new("next")
                        .sm()
                        .outline()
                        .label(t(cx, "common.next"))
                        .disabled(page + 1 >= pages)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.page = page + 1;
                            cx.notify()
                        })),
                ),
        )
    }
}
mod changes;
impl Render for EnvironmentPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.palette().muted_foreground;
        let mut page = column(24.).child(
            column(4.)
                .child(div().type_page_title().child(t(cx, "environment.title")))
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(25.))
                        .text_color(muted)
                        .child(t(cx, "environment.description")),
                ),
        );
        let store = self.status.read(cx);
        if let Some(e) = store.error() {
            page = page.child(self.retry("status-error", e, cx))
        }
        let Some(status) = store.data() else {
            return page.when(store.is_pending(), |p| {
                p.child(skeleton("setup-loading").h(px(160.)).w_full())
            });
        };
        let busy = self.busy(cx);
        let info = self
            .info
            .as_ref()
            .filter(|i| Some(i.env.id.as_str()) == active_id(store));
        let selected = info.map(|i| &i.env).or(status.active_env.as_ref());
        let repair = [selected, status.active_env.as_ref()]
            .into_iter()
            .flatten()
            .any(|e| e.state == EnvStateDto::RepairRequired);
        let setup = |mode, key| {
            let cb = self.props.on_setup.clone();
            Button::new(key)
                .label(t(cx, key))
                .disabled(busy)
                .on_click(move |_, w, cx| cb(mode, w, cx))
        };
        if repair {
            page = page.child(
                Alert::destructive()
                    .title(t(cx, "environment.repair.title"))
                    .child(column(12.).child(t(cx, "environment.repair.hint")).child(
                        row().child(setup(SetupModeDto::Repair, "environment.repair.action").sm()),
                    )),
            )
        }
        if let Some(run) = status
            .run
            .as_ref()
            .filter(|r| matches!(r.status, RunStatusDto::Failed | RunStatusDto::Interrupted))
        {
            let cb = self.props.on_resume.clone();
            page = page.child(
                Alert::new()
                    .title(t(cx, "environment.setupAttention"))
                    .child(
                        column(12.)
                            .child(div().text_color(muted).child(tf(
                                cx,
                                "environment.runStopped",
                                &[("id", (&run.id).into())],
                            )))
                            .child(
                                row().child(
                                    Button::new("resume")
                                        .sm()
                                        .outline()
                                        .label(t(cx, "environment.reviewFailure"))
                                        .on_click(move |_, w, cx| cb(w, cx)),
                                ),
                            ),
                    ),
            )
        }
        if let Some(e) = &self.info_error {
            page = page.child(self.retry("info-error", e, cx))
        }
        if self.info.is_none() && self.info_error.is_none() && selected.is_some() {
            page = page.child(skeleton("info-loading").h(px(160.)).w_full())
        }
        if let Some(e) = selected {
            page = page.child(self.selected(e, info, repair, cx))
        }
        if let Some(i) = info {
            page = page.child(Self::accelerators(i, cx))
        }
        page = page.child(self.packages(cx));
        if selected.is_some() {
            page = page.child(self.changes(cx))
        }
        let modes = [
            (
                SetupModeDto::Repair,
                "common.repair",
                "environment.mode.repairHint",
            ),
            (
                SetupModeDto::ChangeTorch,
                "environment.mode.torch",
                "environment.mode.torchHint",
            ),
            (
                SetupModeDto::ChangePython,
                "environment.mode.python",
                "environment.mode.pythonHint",
            ),
            (
                SetupModeDto::SwitchVenv,
                "environment.mode.venv",
                "environment.mode.venvHint",
            ),
        ];
        page.child(
            Card::new()
                .title(t(cx, "environment.reSetup"))
                .description(t(cx, "environment.reSetupHint"))
                .child(
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap_3()
                        .children(modes.into_iter().map(|(mode, key, hint)| {
                            column(8.)
                                .items_start()
                                .child(setup(mode, key).outline())
                                .child(div().text_color(muted).child(t(cx, hint)))
                        })),
                ),
        )
        .child(self.deletion(cx))
    }
}

#[test]
fn deletion_only_allows_inactive_valid_ids_outside_maintenance() {
    for bad in ["", "active", "-test", "UPPER", "../env", "test_1", "a b"] {
        assert!(!valid_delete(bad, Some("active"), false))
    }
    assert!(!valid_delete("old", None, true));
    assert!(valid_delete(&"a".repeat(64), None, false));
    assert!(!valid_delete(&"a".repeat(65), None, false));
}
