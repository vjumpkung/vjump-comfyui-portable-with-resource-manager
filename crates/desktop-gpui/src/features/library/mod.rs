//! `library-page.tsx`: the model list with its filters, details and dialogs.

mod delete_dialog;
mod details_pane;
mod guard;
mod model_list;
mod model_table;
mod move_dialog;
mod rename_dialog;

use std::{collections::BTreeSet, sync::Arc};

use gpui_kit::component::{dialog::DialogId, input::Input};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Div, Entity, FocusHandle, Focusable as _, FontWeight, Image, ImageFormat,
    SharedString, UniformListScrollHandle, Window, div, px, relative,
};
use presentation::{commands::library::*, ipc::library_dto::*};

use self::{
    delete_dialog::DeleteFlow,
    model_list::{Filters, SortKey, categories_of, filter_models, key, size},
    move_dialog::MoveModel,
    rename_dialog::RenameModel,
};
use crate::shared::{
    backend::Backend,
    callbacks::Action,
    format::label as words,
    i18n::{t, tf},
    stores::LibraryStore,
    theme::{MONO_FONT, PaletteExt as _, RADIUS_LG, focus_ring},
    ui::*,
};

#[derive(Clone)]
pub struct LibraryPageProps {
    pub on_stop_comfy: Action<()>,
}

/// The facts a model's details are read from; a change fetches them again.
#[derive(Clone, PartialEq)]
struct DetailsKey {
    key: String,
    modified: u64,
    version: Option<u64>,
    preview: bool,
    info: bool,
}

impl DetailsKey {
    fn of(model: &ModelEntryDto) -> Self {
        Self {
            key: key(&model.location),
            modified: model.modified_ms.to_bits(),
            version: model.civitai_version_id.map(f64::to_bits),
            preview: model.sidecars.preview,
            info: model.sidecars.civitai_info,
        }
    }
}

pub struct LibraryPage {
    props: LibraryPageProps,
    store: Entity<LibraryStore>,
    search: Entity<InputState>,
    filters: Filters,
    selected: BTreeSet<String>,
    active_key: Option<String>,
    details_key: Option<DetailsKey>,
    civitai: Option<CivitaiInfoDto>,
    preview: Option<Arc<Image>>,
    identifying: bool,
    recovery: bool,
    /// The status sequence the recovery flag was last read for.
    checked: Option<f64>,
    warnings_open: bool,
    list_focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

/// What a dialog's frame needs to know about the view inside it.
trait DialogBody: Render + Sized {
    fn title(&self, cx: &App) -> SharedString;

    /// While true, Escape, the overlay and the close button do nothing.
    fn locked(&self) -> bool {
        false
    }

    fn opened(&mut self, id: DialogId);

    /// Runs once the dialog is open, which takes focus for itself first.
    fn focus_first(&mut self, _: &mut Window, _: &mut Context<Self>) {}
}

fn open_dialog<V: DialogBody>(view: &Entity<V>, window: &mut Window, cx: &mut App) {
    let body = view.clone();
    let id = dialogs::open(window, cx, move |dialog, _, cx| {
        let view = body.read(cx);
        let (title, locked) = (view.title(cx), view.locked());
        let handle = body.clone();
        dialog
            .title(title)
            .close_button(!locked)
            .keyboard(!locked)
            .overlay_closable(!locked)
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| !handle.read(cx).locked())
            .child(body.clone())
    });
    view.update(cx, |view, cx| {
        view.opened(id);
        view.focus_first(window, cx);
    });
}

/// The description under a dialog's title, then the content at the design's spacing.
fn dialog_body(cx: &App, description: SharedString) -> Div {
    div().flex().flex_col().gap_6().line_height(px(20.)).child(
        div()
            .text_color(cx.palette().muted_foreground)
            .child(description),
    )
}

fn dialog_footer() -> Div {
    div().flex().flex_wrap().justify_end().gap_2()
}

// The presentation command emits standard padded base64 PNG data URLs.
fn preview_bytes(url: &str) -> Option<Vec<u8>> {
    let data = url.strip_prefix("data:image/png;base64,")?;
    let mut output = Vec::with_capacity(data.len() / 4 * 3);
    let mut bits = 0u32;
    let mut count = 0;
    for ch in data.trim_end_matches('=').bytes() {
        let digit = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(digit);
        count += 6;
        if count >= 8 {
            count -= 8;
            output.push((bits >> count) as u8)
        }
    }
    output.starts_with(b"\x89PNG\r\n\x1a\n").then_some(output)
}

impl LibraryPage {
    pub fn new(props: LibraryPageProps, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(t(cx, "library.searchHint")));
        cx.subscribe(&search, |page, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.filters.search = input.read(cx).value().to_string();
                cx.notify();
            }
        })
        .detach();
        let store = LibraryStore::acquire(cx);
        cx.observe(&store, |page, _, cx| {
            page.sync_details(cx);
            page.check_operations(cx);
        })
        .detach();
        let mut page = Self {
            props,
            store,
            search,
            filters: Filters::default(),
            selected: BTreeSet::new(),
            active_key: None,
            details_key: None,
            civitai: None,
            preview: None,
            identifying: false,
            recovery: false,
            checked: None,
            warnings_open: false,
            list_focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
        };
        page.check_operations(cx);
        page
    }

    fn status<'a>(&self, cx: &'a App) -> Option<&'a LibraryStatusDto> {
        let store = self.store.read(cx);
        store
            .status()
            .or_else(|| store.snapshot().map(|snapshot| &snapshot.status))
    }

    /// An interrupted file operation is announced until it has been recovered.
    fn check_operations(&mut self, cx: &mut Context<Self>) {
        if self.store.read(cx).snapshot().is_none() {
            return;
        }
        let sequence = self.status(cx).map(|status| status.sequence);
        if self.checked == sequence {
            return;
        }
        self.checked = sequence;
        let task = Backend::call(cx, |s| async move { model_operation_status(&s).await });
        cx.spawn(async move |this, cx| {
            if let Ok(operations) = task.await {
                this.update(cx, |page, cx| {
                    page.recovery = operations.iter().any(|o| o.phase == "recovery_required");
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn activate(&mut self, location: &ModelLocationDto, cx: &mut Context<Self>) {
        self.active_key = Some(key(location));
        self.sync_details(cx);
        cx.notify();
    }

    /// Fetches the CivitAI details and preview of the active model when they changed.
    fn sync_details(&mut self, cx: &mut Context<Self>) {
        let model = self.active_key.as_ref().and_then(|active| {
            let snapshot = self.store.read(cx).snapshot()?;
            snapshot
                .models
                .iter()
                .find(|model| &key(&model.location) == active)
                .cloned()
        });
        let wanted = model.as_ref().map(DetailsKey::of);
        if wanted == self.details_key {
            return;
        }
        self.details_key = wanted.clone();
        self.civitai = None;
        self.preview = None;
        cx.notify();
        let Some(model) = model.filter(|m| m.sidecars.preview || m.sidecars.civitai_info) else {
            return;
        };
        let task = Backend::call(cx, move |s| async move {
            let mut details = model_details(&s, model.location).await?;
            let image = details
                .preview_data_url
                .take()
                .as_deref()
                .and_then(preview_bytes)
                .map(|data| Arc::new(Image::from_bytes(ImageFormat::Png, data)));
            Ok((details.civitai, image))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |page, cx| {
                if page.details_key == wanted
                    && let Ok((civitai, image)) = result
                {
                    page.civitai = civitai;
                    page.preview = image;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn rescan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.store.update(cx, |store, cx| store.rescan(cx));
        cx.spawn_in(window, async move |this, cx| {
            if task.await.is_err() {
                this.update_in(cx, |_, window, cx| {
                    let message = t(cx, "library.scanFailed");
                    toast::error(window, cx, message);
                })
                .ok();
            }
        })
        .detach();
    }

    /// Shows one model, or the models folder when no location is given.
    fn reveal(
        &mut self,
        location: Option<ModelLocationDto>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = Backend::call(cx, move |s| async move { model_reveal(&s, location).await });
        cx.spawn_in(window, async move |this, cx| {
            if let Err(error) = task.await {
                this.update_in(cx, |_, window, cx| {
                    let message = error_message(cx, &error);
                    toast::error(window, cx, message);
                })
                .ok();
            }
        })
        .detach();
    }

    fn open_rename(&mut self, model: ModelEntryDto, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.weak_entity();
        let view = cx.new(|cx| RenameModel::new(page, model, window, cx));
        open_dialog(&view, window, cx);
    }

    fn open_move(&mut self, model: ModelEntryDto, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.weak_entity();
        let roots = self
            .status(cx)
            .map(|status| status.roots.clone())
            .unwrap_or_default();
        let view = cx.new(|cx| MoveModel::new(page, model, roots, window, cx));
        open_dialog(&view, window, cx);
    }

    fn open_delete(
        &mut self,
        locations: Vec<ModelLocationDto>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = cx.weak_entity();
        let stop = self.props.on_stop_comfy.clone();
        let view = cx.new(|cx| DeleteFlow::new(page, stop, locations, window, cx));
        open_dialog(&view, window, cx);
    }

    /// The shown selection, else the active model if it is shown.
    fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = self.store.read(cx).snapshot().cloned() else {
            return;
        };
        let shown = filter_models(&snapshot.models, &self.filters);
        let models = shown.iter().map(|&i| &snapshot.models[i]);
        let mut targets: Vec<_> = models
            .clone()
            .filter(|m| self.selected.contains(&key(&m.location)))
            .map(|m| m.location.clone())
            .collect();
        if targets.is_empty() {
            targets.extend(
                models
                    .filter(|m| Some(key(&m.location)) == self.active_key)
                    .map(|m| m.location.clone()),
            );
        }
        if !targets.is_empty() {
            self.open_delete(targets, window, cx);
        }
    }

    fn header(
        &self,
        models: &[ModelEntryDto],
        selected: usize,
        scanning: bool,
        cx: &Context<Self>,
    ) -> Div {
        let count = ("count", models.len().into());
        let total: f64 = models.iter().map(|m| m.size).sum();
        let summary = if models.is_empty() {
            tf(cx, "library.summaryEmpty", &[count])
        } else if selected > 0 {
            tf(
                cx,
                "library.summarySelected",
                &[
                    count,
                    ("size", size(total).into()),
                    ("selected", selected.into()),
                ],
            )
        } else {
            tf(
                cx,
                "library.summary",
                &[count, ("size", size(total).into())],
            )
        };
        let mut actions = div().flex().flex_wrap().gap_2();
        if selected > 0 {
            actions = actions.child(
                Button::new("library-delete-selected")
                    .outline()
                    .label(tf(
                        cx,
                        "library.deleteSelected",
                        &[("count", selected.into())],
                    ))
                    .on_click(cx.listener(|page, _, window, cx| page.ask_delete(window, cx))),
            );
        }
        let actions = actions
            .child(
                Button::new("library-rescan")
                    .outline()
                    .icon(Lucide::RefreshCw)
                    .label(t(cx, "library.rescan"))
                    .loading(scanning)
                    .disabled(scanning)
                    .on_click(cx.listener(|page, _, window, cx| page.rescan(window, cx))),
            )
            .child(
                Button::new("library-open-folder")
                    .outline()
                    .icon(Lucide::FolderOpen)
                    .label(t(cx, "common.openFolder"))
                    .on_click(cx.listener(|page, _, window, cx| page.reveal(None, window, cx))),
            );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .child(div().type_page_title().child(t(cx, "library.title")))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(relative(1.65))
                            .text_color(cx.palette().muted_foreground)
                            .child(summary),
                    ),
            )
            .child(actions)
    }

    fn alerts(
        &self,
        status: &LibraryStatusDto,
        cx: &mut Context<Self>,
    ) -> Vec<gpui_kit::AnyElement> {
        let p = *cx.palette();
        let alert = |title: SharedString, text: SharedString| {
            Alert::new()
                .icon(Lucide::TriangleAlert)
                .title(title)
                .description(text)
        };
        let mut alerts = Vec::new();
        if status.watcher != WatcherStateDto::Native {
            let text = if status.watcher == WatcherStateDto::Polling {
                "library.watcher.polling"
            } else {
                "library.watcher.disabled"
            };
            alerts.push(alert(t(cx, "library.watcher.title"), t(cx, text)).into_any_element());
        }
        if self.recovery {
            alerts.push(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(t(cx, "library.recovery.title"))
                    .description(t(cx, "library.recovery.hint"))
                    .into_any_element(),
            );
        }
        let unavailable = status
            .roots
            .iter()
            .filter(|r| r.state != RootStateDto::Ready)
            .map(|r| r.label.as_str())
            .collect::<Vec<_>>();
        if !unavailable.is_empty() {
            let text = tf(
                cx,
                "library.unavailable.hint",
                &[("folders", unavailable.join(", ").into())],
            );
            alerts.push(alert(t(cx, "library.unavailable.title"), text).into_any_element());
        }
        if !status.warnings.is_empty() {
            let open = self.warnings_open;
            let summary = tf(
                cx,
                "library.scanWarnings",
                &[("count", status.warnings.len().into())],
            );
            let lines = status.warnings.iter().take(50).map(|warning| {
                let code = serde_json::to_value(warning.code)
                    .ok()
                    .and_then(|value| value.as_str().map(words))
                    .unwrap_or_default();
                div().child(format!("{code}: {}", warning.detail))
            });
            alerts.push(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .text_color(p.muted_foreground)
                    .text_sm()
                    .child(
                        Button::new("library-warnings")
                            .ghost()
                            .icon(if open {
                                Lucide::ChevronDown
                            } else {
                                Lucide::ChevronRight
                            })
                            .label(summary)
                            .px_0()
                            .h_auto()
                            .font_weight(FontWeight::NORMAL)
                            .on_click(cx.listener(|page, _, _, cx| {
                                page.warnings_open = !page.warnings_open;
                                cx.notify();
                            })),
                    )
                    .when(open, |this| {
                        this.child(
                            div()
                                .mt_2()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .font_family(MONO_FONT)
                                .text_xs()
                                .children(lines),
                        )
                    })
                    .into_any_element(),
            );
        }
        alerts
    }

    fn filter_bar(
        &self,
        models: &[ModelEntryDto],
        roots: &[RootDto],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = *cx.palette();
        let focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        let search = Input::new(&self.search)
            .h_10()
            .px_3()
            .rounded(RADIUS_LG)
            .bg(p.card)
            .text_sm()
            .aria_label(t(cx, "library.search"))
            .prefix(
                div()
                    .mr(px(2.))
                    .text_color(p.muted_foreground)
                    .child(icon(Lucide::Search)),
            );
        let categories: Vec<_> =
            std::iter::once(SelectOption::new("", t(cx, "library.allCategories")))
                .chain(
                    categories_of(models)
                        .into_iter()
                        .map(|name| SelectOption::new(name.clone(), name)),
                )
                .collect();
        let sorts = [
            ("name", "common.name"),
            ("category", "common.category"),
            ("size", "common.size"),
            ("modified", "library.modified"),
        ]
        .map(|(value, text)| SelectOption::new(value, t(cx, text)));
        let sort = match self.filters.sort {
            SortKey::Name => "name",
            SortKey::Category => "category",
            SortKey::Size => "size",
            SortKey::Modified => "modified",
        };
        let direction = if self.filters.descending {
            "library.descending"
        } else {
            "library.ascending"
        };
        let mut bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w(px(224.))
                    .child(search)
                    .when(focused, |this| {
                        this.child(focus_ring(RADIUS_LG, px(0.), cx))
                    }),
            )
            .child(
                OptionsSelect::new("library-category")
                    .accessibility_label(t(cx, "common.category"))
                    .value(self.filters.category.clone())
                    .options(categories)
                    .w_auto()
                    .flex_none()
                    .on_change(cx.listener(|page, value: &SharedString, _, cx| {
                        page.filters.category = value.to_string();
                        cx.notify();
                    })),
            );
        if roots.len() > 1 {
            let folders: Vec<_> =
                std::iter::once(SelectOption::new("", t(cx, "library.allFolders")))
                    .chain(
                        roots
                            .iter()
                            .map(|r| SelectOption::new(r.id.clone(), r.label.clone())),
                    )
                    .collect();
            bar = bar.child(
                OptionsSelect::new("library-root")
                    .accessibility_label(t(cx, "library.modelFolder"))
                    .value(self.filters.root.clone())
                    .options(folders)
                    .w_auto()
                    .flex_none()
                    .on_change(cx.listener(|page, value: &SharedString, _, cx| {
                        page.filters.root = value.to_string();
                        cx.notify();
                    })),
            );
        }
        bar.child(
            OptionsSelect::new("library-sort")
                .accessibility_label(t(cx, "library.sortBy"))
                .value(sort)
                .options(sorts)
                .w_auto()
                .flex_none()
                .on_change(cx.listener(|page, value: &SharedString, _, cx| {
                    page.filters.sort = match value.as_ref() {
                        "category" => SortKey::Category,
                        "size" => SortKey::Size,
                        "modified" => SortKey::Modified,
                        _ => SortKey::Name,
                    };
                    cx.notify();
                })),
        )
        .child(
            Button::new("library-direction")
                .outline()
                .label(t(cx, direction))
                .on_click(cx.listener(|page, _, _, cx| {
                    page.filters.descending = !page.filters.descending;
                    cx.notify();
                })),
        )
    }
}

impl Render for LibraryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let snapshot = self.store.read(cx).snapshot().cloned();
        let status = self.status(cx).cloned();
        let scanning = self.store.read(cx).rescanning()
            || status.as_ref().is_some_and(|status| status.scanning);
        let models = snapshot.as_ref().map_or(&[][..], |s| s.models.as_slice());
        let roots = status.as_ref().map_or(&[][..], |s| s.roots.as_slice());
        let shown = filter_models(models, &self.filters);
        let selected = shown
            .iter()
            .filter(|&&i| self.selected.contains(&key(&models[i].location)))
            .count();

        let mut page = div()
            .flex()
            .flex_col()
            .gap_6()
            .child(self.header(models, selected, scanning, cx));
        if let Some(status) = &status {
            page = page.children(self.alerts(status, cx));
        }
        page = page.child(self.filter_bar(models, roots, window, cx));
        let Some(snapshot) = &snapshot else {
            return page.child(
                div()
                    .text_sm()
                    .text_color(p.muted_foreground)
                    .child(t(cx, "library.loading")),
            );
        };
        if snapshot.models.is_empty() {
            return page.child(
                EmptyState::new(t(cx, "library.empty"))
                    .icon(Lucide::Boxes)
                    .description(t(cx, "library.emptyHint")),
            );
        }
        if shown.is_empty() {
            return page.child(
                EmptyState::new(t(cx, "library.noMatch"))
                    .description(t(cx, "library.changeFilters")),
            );
        }
        let active = shown
            .iter()
            .map(|&i| &snapshot.models[i])
            .find(|m| Some(key(&m.location)) == self.active_key);
        // The details sit beside the table from the `lg` breakpoint.
        let wide = window.viewport_size().width >= px(1024.);
        let pane = active.map(|model| {
            div()
                .when(wide, |this| this.w(px(384.)).flex_none())
                .child(self.details_pane(model, cx))
        });
        let table = div()
            .id("library-table-scroll")
            .min_w_0()
            .when(wide, |this| this.flex_1())
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .child(div().min_w(px(928.)).child(self.model_table(
                snapshot,
                shown.into(),
                window,
                cx,
            )));
        page.child(
            div()
                .flex()
                .when(!wide, |this| this.flex_col())
                .when(wide, |this| this.items_start())
                .gap_4()
                .child(table)
                .children(pane),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{ScrollDelta, TestAppContext, Window, point, px};
    use presentation::ipc::library_dto::*;

    use super::{
        LibraryPage, LibraryPageProps,
        model_list::{
            Filters, SortKey, categories_of, destination, extension, filter_models, key, size,
        },
        preview_bytes,
    };
    use crate::features::comfy_runtime::test_support::{act, offline, open_page};
    use crate::shared::stores::Stores;

    fn model(name: &str, category: &str, bytes: f64, modified_ms: f64) -> ModelEntryDto {
        ModelEntryDto {
            location: ModelLocationDto {
                root_id: "models".into(),
                path: format!("{category}/{name}"),
            },
            category: category.into(),
            name: name.into(),
            subfolder: String::new(),
            size: bytes,
            modified_ms,
            sha256: None,
            source_job_id: None,
            civitai_version_id: None,
            sidecars: SidecarsDto {
                preview: false,
                civitai_info: false,
                json: false,
            },
        }
    }

    #[test]
    fn filters_by_search_category_and_root() {
        let mut models = vec![
            model("Dreamshaper.safetensors", "checkpoints", 1., 1.),
            model("detail.safetensors", "loras", 1., 1.),
            model("other.pt", "vae", 1., 1.),
        ];
        models[1].subfolder = "style".into();
        models[2].location.root_id = "extra-1".into();
        let names = |filters: Filters| {
            filter_models(&models, &filters)
                .into_iter()
                .map(|i| models[i].name.clone())
                .collect::<Vec<_>>()
        };
        let search = |text: &str| Filters {
            search: text.into(),
            ..Filters::default()
        };
        assert_eq!(names(search("DREAM")), ["Dreamshaper.safetensors"]);
        assert_eq!(names(search("style")), ["detail.safetensors"]);
        assert_eq!(
            names(Filters {
                category: "loras".into(),
                ..Filters::default()
            }),
            ["detail.safetensors"]
        );
        assert_eq!(
            names(Filters {
                root: "extra-1".into(),
                ..Filters::default()
            }),
            ["other.pt"]
        );
        assert!(names(search("nothing")).is_empty());
        assert_eq!(categories_of(&models), ["checkpoints", "loras", "vae"]);
    }

    #[test]
    fn sorts_names_naturally_and_both_directions() {
        let models = [
            model("m10.pt", "vae", 5., 30.),
            model("m2.pt", "vae", 9., 10.),
            model("m1.pt", "vae", 7., 20.),
        ];
        let order = |sort, descending| {
            filter_models(
                &models,
                &Filters {
                    sort,
                    descending,
                    ..Filters::default()
                },
            )
        };
        assert_eq!(order(SortKey::Name, false), [2, 1, 0]);
        assert_eq!(order(SortKey::Size, false), [0, 2, 1]);
        assert_eq!(order(SortKey::Modified, true), [0, 2, 1]);
    }

    #[test]
    fn names_collate_like_the_browser() {
        let models = [
            model("ลาย.pt", "vae", 1., 1.),
            model("flux1-dev.pt", "vae", 1., 1.),
            model("โมเดล.pt", "vae", 1., 1.),
            model("flux_realism.pt", "vae", 1., 1.),
        ];
        assert_eq!(filter_models(&models, &Filters::default()), [3, 1, 2, 0]);
    }

    #[test]
    fn arrow_and_page_navigation_stay_in_bounds() {
        assert_eq!(destination("pageup", 2, 205), Some(0));
        assert_eq!(destination("pagedown", 199, 205), Some(204));
        assert_eq!(destination("up", 0, 205), Some(0));
        assert_eq!(destination("down", 200, 205), Some(201));
        assert_eq!(destination("end", 0, 205), Some(204));
        assert_eq!(destination("home", 204, 205), Some(0));
        assert_eq!(destination("down", 0, 0), None);
        assert_eq!(destination("delete", 0, 205), None);
    }
    #[test]
    fn accepts_only_png_previews() {
        assert_eq!(
            preview_bytes("data:image/png;base64,iVBORw0KGgo=").unwrap(),
            b"\x89PNG\r\n\x1a\n"
        );
        assert!(preview_bytes("https://example.invalid/").is_none())
    }
    #[test]
    fn extensions_match_rename_confirmation() {
        assert_eq!(extension(".model"), "");
        assert_eq!(extension("a.b.ckpt"), ".ckpt");
        assert_ne!(extension("a.PT"), extension("a.pt"))
    }
    #[test]
    fn formats_binary_units() {
        assert_eq!(size(1536.), "1.5 KiB");
        assert_eq!(size(f64::NAN), "0 B")
    }
    #[test]
    fn identity_includes_root() {
        let mut l = ModelLocationDto {
            root_id: "one".into(),
            path: "m".into(),
        };
        let a = key(&l);
        l.root_id = "two".into();
        assert_ne!(a, key(&l))
    }

    #[gpui_kit::test]
    fn a_page_mounts_only_the_models_in_view(cx: &mut TestAppContext) {
        offline(cx);
        let snapshot = LibrarySnapshotDto {
            revision: 1.,
            models: (0..150)
                .map(|i| model(&format!("m{i:03}.pt"), "vae", 1., 1.))
                .collect(),
            status: LibraryStatusDto {
                sequence: 1.,
                roots: Vec::new(),
                warnings: Vec::new(),
                scanning: false,
                watcher: WatcherStateDto::Native,
            },
        };
        cx.update(|cx| {
            let store = Stores::global(cx).library.clone();
            store.update(cx, |store, _| store.replace(snapshot));
        });
        let props = LibraryPageProps {
            on_stop_comfy: Rc::new(|_| unreachable!()),
        };
        let window_size = gpui_kit::size(px(1200.), px(600.));
        let (_, window) = open_page(cx, window_size, |window, cx| {
            LibraryPage::new(props, window, cx)
        });
        let id = |i: usize| format!("select-models:vae/m{i:03}.pt");
        // The mounted rows, each a 40px step below the one before it.
        let mounted = |window: &mut Window| {
            let rows: Vec<usize> = (0..150)
                .filter(|&i| window.try_find(id(i)).is_some())
                .collect();
            assert!(rows.len() < 25, "{rows:?}");
            for pair in rows.windows(2) {
                let top = |i| window.find(id(i)).bounds().top();
                assert_eq!(pair[1], pair[0] + 1, "{rows:?}");
                assert_eq!(top(pair[1]) - top(pair[0]), px(40.), "{rows:?}");
            }
            rows
        };
        let rows = act(cx, window, |window, _| mounted(window));
        assert!(rows.contains(&0), "{rows:?}");
        act(cx, window, |window, cx| {
            window.scroll(id(2), ScrollDelta::Pixels(point(px(0.), px(-2000.))), cx);
        });
        let rows = act(cx, window, |window, _| mounted(window));
        assert!(rows.contains(&50) && !rows.contains(&0), "{rows:?}");
    }
}
