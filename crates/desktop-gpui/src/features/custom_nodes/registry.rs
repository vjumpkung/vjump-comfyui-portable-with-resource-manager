//! `registry-browser.tsx` and `use-registry.ts`: the Comfy Registry. Remote text is shown
//! as plain text only.

use std::time::Duration;

use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, Role, SharedString, Window, div, prelude::*, px,
};
use presentation::{
    commands::nodes,
    ipc::{error::IpcError, node_dto::*},
};

use super::model::{DASH, format_count, format_fetched};
use super::page::{CustomNodesPage, search_field};
use super::{chips, chips::chip};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    theme::{MONO_FONT, PaletteExt as _, RADIUS_XL},
    ui::{
        Alert, BadgeVariant, Button, EmptyState, InputEvent, InputState, Lucide, OptionsSelect,
        SelectOption, TypeRoles as _, error_message, sized_icon,
    },
};

/// The backend allows at most 200 per page.
const LIMITS: [u32; 4] = [25, 50, 100, 200];
const DEFAULT_LIMIT: u32 = 50;
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, PartialEq)]
struct Query {
    search: String,
    page: u32,
    limit: u32,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            search: String::new(),
            page: 1,
            limit: DEFAULT_LIMIT,
        }
    }
}

impl Query {
    fn input(&self, refresh: bool) -> RegistrySearchInput {
        RegistrySearchInput {
            search: self.search.clone(),
            page: self.page,
            limit: self.limit,
            refresh,
        }
    }
}

pub(super) struct Registry {
    pub open: bool,
    search: Entity<InputState>,
    query: Query,
    /// The page shown, with the query it answers.
    data: Option<(Query, RegistryPageDto)>,
    loading: bool,
    error: Option<IpcError>,
    refreshing: bool,
    /// A failed manual refresh; distinct from a stale cache.
    refresh_error: Option<(Query, IpcError)>,
    generation: u64,
    typing: u64,
}

impl Registry {
    pub fn new(window: &mut Window, cx: &mut Context<CustomNodesPage>) -> Self {
        let hint = t(cx, "customNodes.registry.searchHint");
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        cx.subscribe(&search, |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.debounce_search(cx);
            }
        })
        .detach();
        Self {
            open: false,
            search,
            query: Query::default(),
            data: None,
            loading: false,
            error: None,
            refreshing: false,
            refresh_error: None,
            generation: 0,
            typing: 0,
        }
    }

    /// The data belongs to an earlier query while the new one loads: not installable.
    fn placeholder(&self) -> bool {
        self.data
            .as_ref()
            .is_some_and(|(query, _)| *query != self.query)
    }
}

impl CustomNodesPage {
    /// Opening starts a fresh browser, as mounting the component does.
    pub(super) fn toggle_registry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let registry = &mut self.registry;
        registry.open = !registry.open;
        cx.notify();
        if !registry.open {
            return;
        }
        registry.query = Query::default();
        registry.data = None;
        registry.refreshing = false;
        registry.refresh_error = None;
        registry
            .search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.fetch_registry(cx);
    }

    fn debounce_search(&mut self, cx: &mut Context<Self>) {
        self.registry.typing += 1;
        let typing = self.registry.typing;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            let _ = this.update(cx, |page, cx| {
                let registry = &mut page.registry;
                if !registry.open || registry.typing != typing {
                    return;
                }
                let search = registry.search.read(cx).value().trim().to_string();
                if registry.query.search != search {
                    registry.query.search = search;
                    registry.query.page = 1;
                    page.fetch_registry(cx);
                }
            });
        })
        .detach();
    }

    fn fetch_registry(&mut self, cx: &mut Context<Self>) {
        let registry = &mut self.registry;
        registry.generation += 1;
        registry.loading = true;
        registry.error = None;
        let generation = registry.generation;
        let query = registry.query.clone();
        let input = query.input(false);
        let task = Backend::call(cx, move |s| async move {
            nodes::node_registry_search(&s, input).await
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                let registry = &mut page.registry;
                if registry.generation != generation {
                    return;
                }
                registry.loading = false;
                match result {
                    Ok(data) => registry.data = Some((query, data)),
                    Err(error) => {
                        registry.data = None;
                        registry.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A one-shot request past the cache; ordinary queries always send `refresh: false`.
    fn refresh_registry(&mut self, cx: &mut Context<Self>) {
        let registry = &mut self.registry;
        registry.refreshing = true;
        registry.refresh_error = None;
        let query = registry.query.clone();
        let input = query.input(true);
        let task = Backend::call(cx, move |s| async move {
            nodes::node_registry_search(&s, input).await
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                let registry = &mut page.registry;
                registry.refreshing = false;
                match result {
                    Ok(data) if registry.query == query => {
                        registry.data = Some((query, data));
                        registry.error = None;
                    }
                    Ok(_) => {}
                    Err(error) => registry.refresh_error = Some((query, error)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn set_query(&mut self, page: u32, limit: u32, cx: &mut Context<Self>) {
        let query = &mut self.registry.query;
        let next = Query {
            search: query.search.clone(),
            page: if limit == query.limit { page.max(1) } else { 1 },
            limit,
        };
        if *query != next {
            *query = next;
            self.fetch_registry(cx);
        }
    }

    pub(super) fn registry_browser(
        &self,
        install_reason: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *cx.palette();
        let registry = &self.registry;
        let placeholder = registry.placeholder();
        let reason = if placeholder {
            Some(t(cx, "customNodes.registry.loadingNew"))
        } else {
            install_reason
        };
        let page = cx.weak_entity();
        let limit = registry.query.limit;

        let controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w(px(224.)).child(search_field(
                &registry.search,
                t(cx, "customNodes.registry.search"),
                window,
                cx,
            )))
            .child(
                OptionsSelect::new("registry-limit")
                    .w_auto()
                    .flex_none()
                    .accessibility_label(t(cx, "customNodes.registry.pageLimit"))
                    .options(LIMITS.iter().map(|limit| {
                        SelectOption::new(
                            limit.to_string(),
                            tf(
                                cx,
                                "customNodes.registry.perPage",
                                &[("limit", (*limit).into())],
                            ),
                        )
                    }))
                    .value(limit.to_string())
                    .on_change(move |value, _, cx| {
                        if let Ok(limit) = value.parse() {
                            let _ = page.update(cx, |page, cx| page.set_query(1, limit, cx));
                        }
                    }),
            )
            .child(
                Button::new("registry-refresh")
                    .outline()
                    .icon(Lucide::RefreshCw)
                    .loading(registry.refreshing)
                    .label(t(cx, "common.refresh"))
                    .disabled(registry.refreshing)
                    .on_click(cx.listener(|page, _, _, cx| page.refresh_registry(cx))),
            );

        let mut section = div()
            .id("registry")
            .role(Role::Region)
            .aria_label("Comfy Registry")
            .flex()
            .flex_col()
            .gap_4()
            .child(controls);

        let data = registry.data.as_ref().map(|(_, data)| data);
        if let Some(data) = data {
            let total = format_count(Some(data.total));
            section = section.child(div().text_sm().text_color(p.muted_foreground).child(tf(
                cx,
                if registry.loading {
                    "customNodes.registry.fetchedUpdating"
                } else {
                    "customNodes.registry.fetched"
                },
                &[
                    ("count", data.total.into()),
                    ("date", format_fetched(&data.fetched_at).into()),
                    ("total", total.into()),
                ],
            )));
            if data.stale {
                section = section.child(
                    Alert::new()
                        .icon(Lucide::TriangleAlert)
                        .title(t(cx, "customNodes.registry.cachedTitle"))
                        .description(t(cx, "customNodes.registry.cachedHint")),
                );
            }
        }
        if let Some((query, error)) = &registry.refresh_error
            && *query == registry.query
        {
            let (title, body) = load_failure(error, cx);
            section = section.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(tf(
                        cx,
                        "customNodes.registry.refreshFailed",
                        &[("title", title.into())],
                    ))
                    .description(tf(
                        cx,
                        "customNodes.registry.notRefreshed",
                        &[("error", body.into())],
                    )),
            );
        }
        if let Some(error) = &registry.error {
            let (title, body) = load_failure(error, cx);
            section = section.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(title)
                    .description(body)
                    .child(
                        div().mt_3().flex().child(
                            Button::new("registry-retry")
                                .outline()
                                .sm()
                                .label(t(cx, "common.tryAgain"))
                                .on_click(cx.listener(|page, _, _, cx| page.fetch_registry(cx))),
                        ),
                    ),
            );
        }

        match data {
            None if registry.error.is_none() => {
                section = section.child(
                    div()
                        .text_sm()
                        .text_color(p.muted_foreground)
                        .child(t(cx, "customNodes.registry.loading")),
                );
            }
            Some(data) if data.nodes.is_empty() => {
                section = section.child(
                    EmptyState::new(t(cx, "customNodes.registry.noMatch"))
                        .description(t(cx, "customNodes.registry.changeSearch")),
                );
            }
            Some(data) => {
                section = section.child(
                    div()
                        .id("registry-nodes")
                        .role(Role::List)
                        .aria_label(t(cx, "customNodes.registry.nodes"))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .children(
                            data.nodes
                                .iter()
                                .map(|node| registry_row(node, reason.clone(), cx)),
                        ),
                );
            }
            None => {}
        }

        if let Some(data) = data {
            let current = registry.query.page;
            let step = |id: &'static str, key: &'static str, disabled: bool| {
                Button::new(id)
                    .outline()
                    .sm()
                    .label(t(cx, key))
                    .disabled(disabled)
            };
            section = section.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        step(
                            "registry-previous",
                            "customNodes.registry.previousPage",
                            placeholder || current <= 1,
                        )
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.set_query(current.saturating_sub(1), limit, cx)
                        })),
                    )
                    .child(div().text_sm().text_color(p.muted_foreground).child(tf(
                        cx,
                        "customNodes.registry.pageOf",
                        &[
                            ("page", data.page.into()),
                            ("total", data.total_pages.max(1).into()),
                        ],
                    )))
                    .child(
                        step(
                            "registry-next",
                            "customNodes.registry.nextPage",
                            placeholder || data.page >= data.total_pages,
                        )
                        .on_click(
                            cx.listener(move |page, _, _, cx| {
                                page.set_query(current + 1, limit, cx)
                            }),
                        ),
                    ),
            );
        }
        section.into_any_element()
    }
}

fn load_failure(error: &IpcError, cx: &App) -> (SharedString, SharedString) {
    match error.code.as_str() {
        "registry_refused" => (
            t(cx, "customNodes.registry.refused"),
            error.message.clone().into(),
        ),
        "registry_offline" => (
            t(cx, "customNodes.registry.unreachable"),
            tf(
                cx,
                "customNodes.registry.noCache",
                &[("error", (&error.message).into())],
            ),
        ),
        _ => (
            t(cx, "customNodes.registry.loadFailed"),
            error_message(cx, error),
        ),
    }
}

fn known(value: Option<&str>, cx: &App) -> SharedString {
    value
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.to_string().into())
        .unwrap_or_else(|| t(cx, "common.unknownValue"))
}

fn list(value: Option<&Vec<String>>, cx: &App) -> SharedString {
    match value {
        Some(values) if !values.is_empty() => values.join(", ").into(),
        _ => t(cx, "common.unknownValue"),
    }
}

fn entry(name: SharedString, value: impl IntoElement, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(
            div()
                .type_label()
                .text_color(cx.palette().muted_foreground)
                .child(name),
        )
        .child(value)
}

fn registry_row(
    node: &RegistryNodeDto,
    reason: Option<SharedString>,
    cx: &mut Context<CustomNodesPage>,
) -> AnyElement {
    let p = *cx.palette();
    let id = |part: &str| SharedString::from(format!("registry-{part}-{}", node.id));
    let mono = |text: SharedString| {
        div()
            .font_family(MONO_FONT)
            .text_xs()
            .line_height(px(16.))
            .child(text)
    };

    let mut buttons = div().flex().flex_wrap().gap_2();
    if let Some(repository) = node.repository.clone() {
        buttons = buttons.child(
            Button::new(id("repository"))
                .outline()
                .sm()
                .label(t(cx, "customNodes.registry.repository"))
                .icon_end(Lucide::ExternalLink)
                .accessibility_label(tf(
                    cx,
                    "customNodes.registry.openRepositoryOf",
                    &[("name", (&node.name).into())],
                ))
                .on_click(cx.listener(move |page, _, window, cx| {
                    page.open_repository(repository.clone(), window, cx)
                })),
        );
    }
    let mut install = Button::new(id("install"))
        .sm()
        .label(t(cx, "common.install"))
        .accessibility_label(tf(
            cx,
            "customNodes.installName",
            &[("name", (&node.name).into())],
        ))
        .disabled(reason.is_some())
        .on_click({
            let node = node.clone();
            cx.listener(move |page, _, window, cx| {
                page.open_install(Some(node.clone()), window, cx)
            })
        });
    if let Some(reason) = reason {
        install = install.tooltip(reason);
    }
    buttons = buttons.child(install);

    let description: AnyElement = match node.description.as_deref() {
        Some(text) if !text.trim().is_empty() => div().child(text.to_string()).into_any_element(),
        _ => div()
            .text_color(p.muted_foreground)
            .child(t(cx, "customNodes.registry.noDescription"))
            .into_any_element(),
    };

    let mut support = div()
        .flex()
        .flex_wrap()
        .gap_2()
        .child(chips::support_chip(
            t(cx, "customNodes.registry.os"),
            node.os,
            cx,
        ))
        .child(chips::support_chip(
            t(cx, "customNodes.registry.accelerator"),
            node.accelerator,
            cx,
        ))
        .child(chips::support_chip("ComfyUI".into(), node.comfyui, cx));
    if node.flagged {
        support = support.child(chip(
            Lucide::TriangleAlert,
            BadgeVariant::Accent,
            t(cx, "customNodes.registry.flagged"),
        ));
    }
    if node.deprecated {
        support = support.child(chip(
            Lucide::Archive,
            BadgeVariant::Accent,
            t(cx, "customNodes.registry.deprecated"),
        ));
    }

    let stars = node
        .github_stars
        .map_or_else(|| DASH.to_string(), |v| format_count(Some(v)));

    div()
        .id(id("row"))
        .role(Role::ListItem)
        .flex()
        .flex_col()
        .gap_3()
        .rounded(RADIUS_XL)
        .border_1()
        .border_color(p.border)
        .bg(p.card)
        .p_5()
        .text_sm()
        .line_height(px(20.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_base()
                                .line_height(px(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(node.name.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .text_xs()
                                .line_height(px(16.))
                                .text_color(p.muted_foreground)
                                .child(div().font_family(MONO_FONT).child(node.id.clone()))
                                .child("·")
                                .child(known(node.publisher.as_deref(), cx)),
                        ),
                )
                .child(buttons),
        )
        .child(description)
        .child(
            div()
                .grid()
                .grid_cols(4)
                .gap_x_4()
                .gap_y_1()
                .child(entry(
                    t(cx, "nav.downloads"),
                    div().child(format_count(node.downloads)),
                    cx,
                ))
                .child(entry(
                    t(cx, "customNodes.registry.githubStars"),
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(sized_icon(Lucide::Star, px(12.)))
                        .child(stars),
                    cx,
                ))
                .child(entry(
                    t(cx, "customNodes.registry.latestVersion"),
                    mono(known(node.latest_version.as_deref(), cx)),
                    cx,
                ))
                .child(entry(
                    t(cx, "customNodes.registry.registryStatus"),
                    div().child(known(node.status.as_deref(), cx)),
                    cx,
                )),
        )
        .child(support)
        .child(
            div()
                .grid()
                .grid_cols(3)
                .gap_x_4()
                .gap_y_1()
                .child(entry(
                    t(cx, "customNodes.registry.supportedOs"),
                    div().child(list(node.supported_os.as_ref(), cx)),
                    cx,
                ))
                .child(entry(
                    t(cx, "customNodes.registry.supportedAccelerators"),
                    div().child(list(node.supported_accelerators.as_ref(), cx)),
                    cx,
                ))
                .child(entry(
                    t(cx, "customNodes.registry.supportedComfyui"),
                    mono(known(node.supported_comfyui_version.as_deref(), cx)),
                    cx,
                )),
        )
        .when(!node.warnings.is_empty(), |row| {
            row.child(
                div()
                    .flex()
                    .flex_col()
                    .pl_5()
                    .text_xs()
                    .line_height(px(16.))
                    .children(node.warnings.iter().map(|warning| {
                        div()
                            .relative()
                            .child(div().absolute().left(px(-12.)).child("•"))
                            .child(warning.clone())
                    })),
            )
        })
        .into_any_element()
}
