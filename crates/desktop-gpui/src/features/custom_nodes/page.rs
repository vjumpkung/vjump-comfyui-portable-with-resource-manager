//! `custom-nodes-page.tsx`.

use std::{collections::HashSet, rc::Rc};

use gpui_kit::component::{WindowExt as _, dialog::DialogId, input::Input};
use gpui_kit::{
    AnyElement, App, Context, Entity, Focusable as _, FontWeight, SharedString, Window, div,
    prelude::*, px, relative,
};
use presentation::ipc::{comfy_dto::LifecycleDto, env_dto::SetupPhaseDto, node_dto::*};

use super::CustomNodesPageProps;
use super::actions::{Actions, Busy, Change, NoticeText};
use super::dialogs::Kind;
use super::install::InstallDialog;
use super::model::{filter_nodes, source_label, update_unavailable};
use super::operations::Detail;
use super::registry::Registry;
use super::table::TableState;
use super::update::UpdateDialog;
use super::update_all::UpdateAll;
use crate::shared::{
    i18n::{t, tf},
    stores::{NodesStore, RuntimeStore, SettingsStore, SetupStatusStore},
    theme::{PaletteExt as _, RADIUS_LG, focus_ring},
    ui::{
        Alert, Button, EmptyState, ErrorNotice, InputState, Lucide, OptionsSelect, SelectOption,
        TypeRoles as _, error_message, icon,
    },
};

/// The `lg` breakpoint: the details sit beside the table from here.
const WIDE: f32 = 1024.;
/// The `22rem` details column.
const DETAILS_WIDTH: f32 = 352.;

/// Restarting ComfyUI after a change.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Restart {
    Idle,
    Working,
    Started,
    PortConflict {
        requested: u16,
        suggested: Option<u16>,
    },
}

/// A search box with its icon, as the React `Input` with `pl-9`.
pub(super) fn search_field(
    state: &Entity<InputState>,
    name: SharedString,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let p = *cx.palette();
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    div()
        .relative()
        .w_full()
        .child(
            Input::new(state)
                .prefix(
                    div()
                        .text_color(p.muted_foreground)
                        .child(icon(Lucide::Search)),
                )
                .h_10()
                .px_3()
                .rounded(RADIUS_LG)
                .bg(p.card)
                .text_sm()
                .aria_label(name),
        )
        .when(focused, |this| {
            this.child(focus_ring(RADIUS_LG, px(0.), cx))
        })
        .into_any_element()
}

pub struct CustomNodesPage {
    pub(super) props: CustomNodesPageProps,
    pub(super) nodes: Entity<NodesStore>,
    runtime: Entity<RuntimeStore>,
    setup: Entity<SetupStatusStore>,
    filter: Entity<InputState>,
    source_filter: SharedString,
    enabled_filter: SharedString,
    /// The filtered and sorted rows, recomputed when the list or a filter changes.
    visible: Rc<[InstalledNodeDto]>,
    visible_key: (String, SharedString, SharedString),
    last_list: Option<NodeListDto>,
    pub(super) selected: HashSet<String>,
    pub(super) active: Option<String>,
    pub(super) table: TableState,
    pub(super) registry: Registry,
    pub(super) actions: Actions,
    pub(super) restart: Restart,
    pub(super) install_dialog: Option<Entity<InstallDialog>>,
    pub(super) update_dialog: Option<Entity<UpdateDialog>>,
    pub(super) update_all: Option<Entity<UpdateAll>>,
    pub(super) confirm: Option<(Change, InstalledNodeDto)>,
    pub(super) keep_files: Option<OperationDto>,
    pub(super) detail: Option<Detail>,
    /// The dialog layers this page has open.
    pub(super) shown: Vec<(Kind, DialogId)>,
}

impl CustomNodesPage {
    pub fn new(props: CustomNodesPageProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        SettingsStore::acquire(cx);
        let hint = t(cx, "customNodes.searchHint");
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        cx.observe(&filter, |_, _, cx| cx.notify()).detach();
        // Dialog layers and derived rows follow every change, outside rendering.
        cx.observe_in(&cx.entity(), window, |page, _, window, cx| {
            page.changed(window, cx)
        })
        .detach();
        let handle = window.window_handle();
        cx.on_release(move |page, cx| {
            let shown = std::mem::take(&mut page.shown);
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| {
                    for (_, id) in shown {
                        window.close_dialog_by_id(id, cx);
                    }
                });
            });
        })
        .detach();
        let mut page = Self {
            props,
            nodes: NodesStore::acquire(cx),
            runtime: RuntimeStore::acquire(cx),
            setup: SetupStatusStore::acquire(cx),
            filter,
            source_filter: "all".into(),
            enabled_filter: "all".into(),
            visible: Rc::from(Vec::new()),
            visible_key: Default::default(),
            last_list: None,
            selected: HashSet::new(),
            active: None,
            table: TableState::new(cx),
            registry: Registry::new(window, cx),
            actions: Actions::default(),
            restart: Restart::Idle,
            install_dialog: None,
            update_dialog: None,
            update_all: None,
            confirm: None,
            keep_files: None,
            detail: None,
            shown: Vec::new(),
        };
        page.refresh_rows(cx);
        page
    }

    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let text = self.filter.read(cx).value().to_string();
        let key = (
            text,
            self.source_filter.clone(),
            self.enabled_filter.clone(),
        );
        let manual = t(cx, "customNodes.manualSource");
        let list = self.nodes.read(cx).list();
        let changed = list != self.last_list.as_ref();
        if !changed && key == self.visible_key {
            return;
        }
        let list = list.cloned();
        self.visible = list
            .as_ref()
            .map(|list| {
                filter_nodes(&list.nodes, &key.0, &key.1, &key.2, &manual)
                    .into_iter()
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
            .into();
        self.visible_key = key;
        self.last_list = list;
        // A rescan error is stale once a complete list arrives; an unchanged list
        // leaves it alone.
        if changed
            && self.actions.rescan_error.is_some()
            && self
                .last_list
                .as_ref()
                .is_some_and(|l| !l.refreshing && !l.scan_incomplete)
        {
            self.actions.rescan_error = None;
            cx.notify();
        }
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_rows(cx);
        self.sync_dialogs(window, cx);
        self.sync_log(window, cx);
    }

    /// Setup holds the maintenance gate.
    fn maintenance(&self, cx: &App) -> bool {
        self.setup
            .read(cx)
            .data()
            .is_some_and(|s| s.phase == SetupPhaseDto::RunInProgress)
    }

    /// Why installs are unavailable, or `None`.
    fn install_reason(&self, cx: &App) -> Option<SharedString> {
        let list = self.nodes.read(cx).list();
        let key = if self.maintenance(cx) {
            "customNodes.setupRunningReason"
        } else if list.is_some_and(|l| l.repair_required) {
            "customNodes.repairInstallReason"
        } else if self.actions.working() {
            "customNodes.anotherRequest"
        } else if list.is_some_and(|l| l.scanning) {
            "customNodes.loading"
        } else {
            return None;
        };
        Some(t(cx, key))
    }

    pub(super) fn open_install(
        &mut self,
        node: Option<RegistryNodeDto>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = cx.weak_entity();
        self.install_dialog =
            Some(cx.new(|cx| InstallDialog::new(page, node.map(Box::new), window, cx)));
        cx.notify();
    }

    pub(super) fn open_update(
        &mut self,
        node: InstalledNodeDto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = cx.weak_entity();
        self.update_dialog = Some(cx.new(|cx| UpdateDialog::new(page, node, window, cx)));
        cx.notify();
    }

    /// The ticked rows, or every node that can be updated when none is ticked.
    fn open_update_all(&mut self, cx: &mut Context<Self>) {
        let all = self
            .nodes
            .read(cx)
            .list()
            .map(|l| l.nodes.as_slice())
            .unwrap_or_default();
        let mut scope: Vec<_> = all
            .iter()
            .filter(|n| self.selected.contains(&n.id))
            .cloned()
            .collect();
        if scope.is_empty() {
            scope = all
                .iter()
                .filter(|n| update_unavailable(n, false).is_none())
                .cloned()
                .collect();
        }
        let page = cx.weak_entity();
        let all = cx.new(|_| UpdateAll::new(page, scope));
        cx.observe(&all, |_, _, cx| cx.notify()).detach();
        self.update_all = Some(all);
        cx.notify();
    }

    pub(super) fn go_repair(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialogs(window, cx);
        (self.props.on_repair)(window, cx);
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let list = self.nodes.read(cx).list();
        let all = list.map(|l| l.nodes.as_slice()).unwrap_or_default();
        let repair = list.is_some_and(|l| l.repair_required);
        let scanning = list.is_some_and(|l| l.scanning);
        let loading = self.nodes.read(cx).is_pending() || scanning;
        let waiting = list.is_some_and(|l| !l.pending_reviews.is_empty());
        let selected_count = all.iter().filter(|n| self.selected.contains(&n.id)).count();
        let disabled_count = all.iter().filter(|n| !n.enabled).count();
        let installed = all.len();
        let count = all
            .iter()
            .filter(|n| selected_count == 0 || self.selected.contains(&n.id))
            .filter(|n| update_unavailable(n, false).is_none())
            .count();
        let paused = self.maintenance(cx) || self.actions.working();
        let blocked =
            repair || paused || scanning || waiting || self.actions.review.is_some() || count == 0;
        let reason = self.install_reason(cx);
        let summary = (!loading).then(|| {
            tf(
                cx,
                if selected_count > 0 {
                    "customNodes.summarySelected"
                } else {
                    "customNodes.summary"
                },
                &[
                    (
                        "count",
                        if selected_count > 0 {
                            selected_count
                        } else {
                            installed
                        }
                        .into(),
                    ),
                    ("installed", installed.into()),
                    ("disabled", disabled_count.into()),
                ],
            )
        });
        let update_label = format!(
            "{} ({count})",
            t(
                cx,
                if selected_count > 0 {
                    "customNodes.updateSelected"
                } else {
                    "common.updateAll"
                }
            )
        );

        let mut install = Button::new("install-git")
            .outline()
            .label(t(cx, "customNodes.installGit"))
            .disabled(reason.is_some())
            .on_click(cx.listener(|page, _, window, cx| page.open_install(None, window, cx)));
        if let Some(reason) = reason {
            install = install.tooltip(reason);
        }

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().type_page_title().child(t(cx, "nav.customNodes")))
                    .when_some(summary, |column, summary| {
                        column.child(
                            div()
                                .text_size(px(15.))
                                .line_height(relative(1.65))
                                .text_color(cx.palette().muted_foreground)
                                .child(summary),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("toggle-registry")
                            .outline()
                            .label(t(
                                cx,
                                if self.registry.open {
                                    "customNodes.hideRegistry"
                                } else {
                                    "customNodes.browseRegistry"
                                },
                            ))
                            .on_click(
                                cx.listener(|page, _, window, cx| page.toggle_registry(window, cx)),
                            ),
                    )
                    .child(install)
                    .child(
                        Button::new("update-all")
                            .outline()
                            .label(update_label)
                            .disabled(blocked)
                            .on_click(cx.listener(|page, _, _, cx| page.open_update_all(cx))),
                    )
                    .child(
                        Button::new("open-folder")
                            .outline()
                            .icon(Lucide::FolderOpen)
                            .label(t(cx, "common.openFolder"))
                            .on_click(
                                cx.listener(|page, _, window, cx| page.reveal(None, window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Everything that explains the state of the page, in React's order.
    fn alerts(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut alerts = Vec::new();
        let maintenance = self.maintenance(cx);
        let paused = maintenance || self.actions.working();
        let list = self.nodes.read(cx).list();
        let known = list.is_some();
        let repair = list.is_some_and(|l| l.repair_required);
        let start_blocked = list.is_some_and(|l| l.unresolved.iter().any(|o| o.blocks_start));
        let waiting = list.map(|l| l.pending_reviews.clone()).unwrap_or_default();
        let runtime = self.runtime.read(cx);
        let runtime_busy = runtime.pending().any();
        let running = runtime
            .status()
            .is_some_and(|s| matches!(s.lifecycle, LifecycleDto::Starting | LifecycleDto::Running));
        let buttons = || div().mt_3().flex().flex_wrap().gap_2();

        if maintenance {
            alerts.push(
                Alert::new()
                    .icon(Lucide::LoaderCircle)
                    .title(t(cx, "customNodes.setupRunning"))
                    .description(t(cx, "customNodes.setupPausedHint"))
                    .into_any_element(),
            );
        }
        if repair {
            alerts.push(
                Alert::destructive()
                    .icon(Lucide::Wrench)
                    .title(t(cx, "customNodes.repairTitle"))
                    .child(t(cx, "customNodes.repairHint"))
                    .child(
                        buttons().child(
                            Button::new("repair")
                                .outline()
                                .sm()
                                .label(t(cx, "setup.mode.repair"))
                                .on_click(
                                    cx.listener(|page, _, window, cx| page.go_repair(window, cx)),
                                ),
                        ),
                    )
                    .into_any_element(),
            );
        }
        if running {
            alerts.push(
                Alert::new()
                    .icon(Lucide::TriangleAlert)
                    .title(t(cx, "customNodes.comfyRunning"))
                    .child(t(cx, "customNodes.stopHint"))
                    .child(
                        buttons().child(
                            Button::new("stop-comfy")
                                .outline()
                                .sm()
                                .label(t(cx, "customNodes.stopComfy"))
                                .disabled(runtime_busy)
                                .on_click(cx.listener(|page, _, _, cx| page.stop_running(cx))),
                        ),
                    )
                    .into_any_element(),
            );
        }

        if !waiting.is_empty()
            && self.actions.review.is_none()
            && self.update_all.is_none()
            && self.actions.busy.is_none()
        {
            let manual = t(cx, "customNodes.manualSource");
            let rows: Vec<_> = waiting
                .iter()
                .map(|plan| {
                    let id = |part: &str| SharedString::from(format!("{part}-{}", plan.id));
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .min_w_0()
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!(
                                    "{} · {}",
                                    plan.name,
                                    source_label(&plan.source, &manual)
                                )),
                        )
                        .child(
                            Button::new(id("resume"))
                                .sm()
                                .label(t(cx, "customNodes.resumeReview"))
                                .disabled(paused)
                                .on_click({
                                    let plan = plan.clone();
                                    cx.listener(move |page, _, _, cx| page.resume(plan.clone(), cx))
                                }),
                        )
                        .child(
                            Button::new(id("discard"))
                                .ghost()
                                .sm()
                                .label(t(cx, "customNodes.discard"))
                                .disabled(paused)
                                .on_click({
                                    let plan = plan.id.clone();
                                    cx.listener(move |page, _, _, cx| {
                                        page.discard_pending(plan.clone(), cx)
                                    })
                                }),
                        )
                })
                .collect();
            alerts.push(
                Alert::new()
                    .title(tf(
                        cx,
                        "customNodes.waitingReview",
                        &[("count", waiting.len().into())],
                    ))
                    .child(t(cx, "customNodes.resumeHint"))
                    .child(div().mt_3().flex().flex_col().gap_2().children(rows))
                    .into_any_element(),
            );
        }

        // An install shows its own progress dialog instead.
        if !self.actions.installing()
            && let Some(busy) = &self.actions.busy
        {
            let context = busy.context().label(cx);
            let cancel_requested = self.actions.cancel_requested;
            let mut alert = Alert::new()
                .icon(Lucide::LoaderCircle)
                .title(tf(cx, "customNodes.busy", &[("context", context.into())]))
                .child(t(
                    cx,
                    if cancel_requested {
                        "customNodes.cancelRequested"
                    } else if matches!(busy, Busy::Direct { .. }) {
                        "customNodes.cannotCancel"
                    } else {
                        "customNodes.closingHint"
                    },
                ));
            if matches!(busy, Busy::Prepare { .. }) {
                alert = alert.child(
                    buttons().child(
                        Button::new("cancel-preparation")
                            .outline()
                            .sm()
                            .label(t(cx, "customNodes.cancelPreparation"))
                            .disabled(cancel_requested)
                            .on_click(cx.listener(|page, _, _, cx| page.request_cancel(cx))),
                    ),
                );
            }
            alerts.push(alert.into_any_element());
        }
        // With a review open the failure is shown inside it.
        if self.actions.review.is_none() {
            alerts.extend(self.failure_notice(cx));
        }
        if let Some(notice) = &self.actions.notice {
            let title = match &notice.message {
                NoticeText::Named(key, name) => tf(cx, key, &[("name", name.into())]),
                NoticeText::Key(key) => t(cx, key),
                NoticeText::Updated(count) => tf(
                    cx,
                    "customNodes.updatedCount",
                    &[("count", (*count).into())],
                ),
            };
            let mut alert = Alert::new().title(title);
            if notice.cleanup_pending {
                alert = alert.description(t(cx, "customNodes.cleanupHint"));
            }
            alerts.push(alert.into_any_element());
        }
        if self.actions.restart_offered || self.restart != Restart::Idle {
            let can_restart = known
                && !repair
                && !start_blocked
                && !maintenance
                && !runtime_busy
                && !self.actions.working();
            alerts.push(self.restart_alert(can_restart, cx));
        }
        alerts
    }

    fn restart_alert(&self, can_restart: bool, cx: &mut Context<Self>) -> AnyElement {
        let restart = self.restart;
        let title = match restart {
            Restart::Started => t(cx, "customNodes.restarted"),
            Restart::PortConflict { requested, .. } => tf(
                cx,
                "customNodes.portInUse",
                &[("port", u32::from(requested).into())],
            ),
            Restart::Working => t(cx, "customNodes.restarting"),
            Restart::Idle => t(cx, "customNodes.restartHint"),
        };
        let mut alert = Alert::new().title(title);
        if let Restart::PortConflict { suggested, .. } = restart {
            let mut text = suggested.map_or_else(String::new, |port| {
                tf(
                    cx,
                    "customNodes.portFree",
                    &[("port", u32::from(port).into())],
                )
                .to_string()
            });
            text.push_str(&t(cx, "customNodes.choosePort"));
            alert = alert.child(text);
        }
        if restart == Restart::Idle && !can_restart {
            alert = alert.child(t(cx, "customNodes.restartUnavailable"));
        }
        if restart != Restart::Working {
            let mut buttons = div().mt_3().flex().flex_wrap().gap_2();
            if matches!(restart, Restart::PortConflict { .. }) {
                buttons = buttons.child(
                    Button::new("open-launch-options")
                        .outline()
                        .sm()
                        .label(t(cx, "customNodes.openLaunchOptions"))
                        .on_click(cx.listener(|page, _, window, cx| {
                            page.close_dialogs(window, cx);
                            (page.props.on_open_comfy)(window, cx);
                        })),
                );
            }
            if restart == Restart::Idle && can_restart {
                buttons = buttons.child(
                    Button::new("restart-comfy")
                        .sm()
                        .label(t(cx, "customNodes.restartComfy"))
                        .on_click(cx.listener(|page, _, _, cx| page.restart_comfy(cx))),
                );
            }
            buttons = buttons.child(
                Button::new("dismiss-restart")
                    .ghost()
                    .sm()
                    .label(t(cx, "common.dismiss"))
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.restart = Restart::Idle;
                        page.actions.restart_offered = false;
                        cx.notify();
                    })),
            );
            alert = alert.child(buttons);
        }
        alert.into_any_element()
    }

    fn filters(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let select = |id: &'static str,
                      name: &'static str,
                      value: SharedString,
                      options: Vec<SelectOption>,
                      set: fn(&mut Self, SharedString),
                      cx: &mut Context<Self>| {
            let page = cx.weak_entity();
            OptionsSelect::new(id)
                .w_auto()
                .flex_none()
                .accessibility_label(t(cx, name))
                .options(options)
                .value(value)
                .on_change(move |value, _, cx| {
                    let value = value.clone();
                    let _ = page.update(cx, |page, cx| {
                        set(page, value);
                        cx.notify();
                    });
                })
        };
        let option =
            |value: &'static str, key: &'static str, cx: &App| SelectOption::new(value, t(cx, key));
        let sources = vec![
            option("all", "customNodes.allSources", cx),
            option("registry", "customNodes.source.registry", cx),
            SelectOption::new("git", "Git"),
            option("manual", "customNodes.source.manual", cx),
        ];
        let states = vec![
            option("all", "customNodes.bothStates", cx),
            option("enabled", "customNodes.enabledOnly", cx),
            option("disabled", "customNodes.disabledOnly", cx),
        ];
        let search = search_field(
            &self.filter,
            t(cx, "customNodes.searchInstalled"),
            window,
            cx,
        );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w(px(224.)).child(search))
            .child(select(
                "source-filter",
                "customNodes.sourceKind",
                self.source_filter.clone(),
                sources,
                |page, value| page.source_filter = value,
                cx,
            ))
            .child(select(
                "enabled-filter",
                "customNodes.enabledState",
                self.enabled_filter.clone(),
                states,
                |page, value| page.enabled_filter = value,
                cx,
            ))
            .into_any_element()
    }

    fn installed(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = *cx.palette();
        let store = self.nodes.read(cx);
        let list = store.list();
        let scanning = list.is_some_and(|l| l.scanning);
        let refreshing = list.is_some_and(|l| l.refreshing);
        let incomplete = list.is_some_and(|l| l.scan_incomplete) && !scanning;
        let repair = list.is_some_and(|l| l.repair_required);
        let total = list.map_or(0, |l| l.nodes.len());
        let loading = store.is_pending() || scanning;
        let error = store
            .error()
            .filter(|_| list.is_none() || scanning)
            .cloned();
        let status =
            |text: SharedString| div().text_sm().text_color(p.muted_foreground).child(text);

        let mut section = div().flex().flex_col().gap_4().min_w_0();
        if incomplete && !refreshing {
            section = section.child(Alert::new().description(t(cx, "customNodes.scanIncomplete")));
        }
        if refreshing && !loading {
            section = section.child(status(t(cx, "customNodes.refreshing")));
        }
        section = section.child(self.filters(window, cx));

        if let Some(error) = error {
            let page = cx.weak_entity();
            section = section.child(
                ErrorNotice::new("nodes-error", error_message(cx, &error)).on_retry(
                    move |_, cx| {
                        let _ = page.update(cx, |page, cx| {
                            page.nodes.update(cx, |store, cx| store.refresh(cx));
                        });
                    },
                ),
            );
        } else if loading {
            section = section.child(status(t(cx, "customNodes.loading")));
        } else if total == 0 && incomplete {
        } else if total == 0 {
            section = section.child(
                EmptyState::new(t(cx, "customNodes.emptyTitle"))
                    .icon(Lucide::Puzzle)
                    .description(t(cx, "customNodes.emptyHint")),
            );
        } else if self.visible.is_empty() {
            section = section.child(
                EmptyState::new(t(cx, "customNodes.noMatch"))
                    .description(t(cx, "customNodes.changeFilters")),
            );
        } else {
            let nodes = self.visible.clone();
            let active = nodes
                .iter()
                .position(|n| self.active.as_ref() == Some(&n.id))
                .unwrap_or(0);
            let paused = self.maintenance(cx) || self.actions.working();
            let details = self.node_details(&nodes[active], paused, repair, cx);
            let table = self.installed_table(nodes, active, window, cx);
            let wide = window.viewport_size().width >= px(WIDE);
            let grid = div().flex().gap_4().min_w_0();
            section = section.child(if wide {
                grid.flex_row()
                    .items_start()
                    .child(div().flex_1().min_w_0().child(table))
                    .child(div().w(px(DETAILS_WIDTH)).flex_shrink_0().child(details))
            } else {
                grid.flex_col().child(table).child(details)
            });
        }
        section.into_any_element()
    }
}

impl Render for CustomNodesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.header(cx);
        let alerts = self.alerts(cx);
        let registry = self.registry.open.then(|| {
            let reason = self.install_reason(cx);
            self.registry_browser(reason, window, cx)
        });
        let installed = self.installed(window, cx);
        let (unresolved, recent, scanning, refreshing) =
            self.nodes
                .read(cx)
                .list()
                .map_or_else(Default::default, |l| {
                    (
                        l.unresolved.clone(),
                        l.recent.clone(),
                        l.scanning,
                        l.refreshing,
                    )
                });
        let operations = self.operations_panel(&unresolved, &recent, scanning, refreshing, cx);
        div()
            .id("custom-nodes")
            .flex()
            .flex_col()
            .gap_6()
            .w_full()
            .min_w_0()
            .children(std::iter::once(header))
            .children(alerts)
            .children(registry)
            .child(installed)
            .child(operations)
    }
}
