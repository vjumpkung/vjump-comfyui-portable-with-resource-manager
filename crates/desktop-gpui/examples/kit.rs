//! Every shared component in every variant, for visual checks.
//!
//! ```text
//! cargo run --example kit -- [--page type|controls|forms|feedback|data|overlays]
//!     [--theme light|dark] [--lang en|th] [--open dialog|confirm|toast] [--scroll PIXELS]
//!     [--feed-after MILLISECONDS]
//! ```

use std::{rc::Rc, time::Duration};

use desktop_gpui::{
    AppAssets, init,
    shared::{
        i18n::{self, Language, t, tf},
        theme::{self, MONO_FONT, PaletteExt as _, ThemeSetting},
        ui::*,
    },
};
use gpui_kit::prelude::*;
use gpui_kit::*;

const PAGES: [&str; 6] = ["type", "controls", "forms", "feedback", "data", "overlays"];

const SPECIMEN: &str = "Sphinx of black quartz 0123456789 · ที่นี่ ผู้ใช้ น้ำ ปิ้ง ฟ้า กู้ ญี่ปุ่น ๑๒๓";

struct Gallery {
    page: SharedString,
    name: Entity<InputState>,
    frozen: Entity<InputState>,
    wrong: Entity<InputState>,
    lines: Entity<LogView>,
    stream: Entity<LogView>,
    /// What the two logs have been fed, for the append and flood buttons.
    line_source: Vec<String>,
    stream_source: String,
    checked: bool,
    pressed: bool,
    source: SharedString,
    area: SharedString,
    choice: SharedString,
    scroll: ScrollHandle,
}

impl Gallery {
    fn new(page: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(t(cx, "common.filter")));
        let frozen = cx.new(|cx| InputState::new(window, cx).default_value("models/checkpoints"));
        let wrong = cx.new(|cx| InputState::new(window, cx).default_value("ไฟล์ ที่ ผิด"));
        let line_source = [
            "[1/4] Cloning repository",
            "info: resolved 128 packages in 1.42s",
            "\x1b[33mWARNING\x1b[0m: torch is deprecated on this index",
            "Downloading torch 45% |████████          |",
            "ERROR: failed to build wheel — Traceback follows",
            "ติดตั้งโมเดลสำเร็จ: successfully installed ผู้ใช้ น้ำ ปิ้ง",
            "done",
        ]
        .map(String::from)
        .to_vec();
        let mut stream_source = String::new();
        for step in 1..=40 {
            stream_source.push_str(&format!("Loading weights {step}\n"));
        }
        stream_source.push_str("Sampling  10%\rSampling 100% done\n");
        stream_source.push_str("To see the GUI go to: http://127.0.0.1:8188\n");

        let lines = cx.new(|cx| LogView::lines(window, cx));
        lines.update(cx, |log, cx| log.set_lines(&line_source, None, window, cx));
        let stream = cx.new(|cx| LogView::stream("runtime.comfyLog", window, cx));
        stream.update(cx, |log, cx| {
            log.set_stream(&stream_source, stream_source.len() as u64, window, cx)
        });
        Self {
            page,
            name,
            frozen,
            wrong,
            lines,
            stream,
            line_source,
            stream_source,
            checked: true,
            pressed: true,
            source: "git".into(),
            area: "output".into(),
            choice: "date".into(),
            scroll: ScrollHandle::new(),
        }
    }
}

/// A handler that stores the new value in one field of the gallery.
fn store<T: Clone + 'static>(
    gallery: &Entity<Gallery>,
    field: fn(&mut Gallery) -> &mut T,
) -> impl Fn(&T, &mut Window, &mut App) + 'static {
    let gallery = gallery.clone();
    move |value, _, cx| {
        gallery.update(cx, |gallery, cx| {
            *field(gallery) = value.clone();
            cx.notify();
        })
    }
}

fn section(title: &'static str) -> Div {
    div().flex().flex_col().gap_3().w_full().child(
        div()
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .child(title),
    )
}

fn row() -> Div {
    div().flex().flex_row().flex_wrap().items_center().gap_3()
}

fn type_page(cx: &App) -> Div {
    let p = *cx.palette();
    let weights = [
        ("400", FontWeight::NORMAL),
        ("500", FontWeight::MEDIUM),
        ("600", FontWeight::SEMIBOLD),
        ("700", FontWeight::BOLD),
    ];
    let swatches = [
        ("background", p.background),
        ("card", p.card),
        ("primary", p.primary),
        ("secondary", p.secondary),
        ("accent", p.accent),
        ("muted", p.muted),
        ("border", p.border),
        ("input", p.input),
        ("ring", p.ring),
        ("ink", p.ink),
        ("pink_ink", p.pink_ink),
        ("destructive", p.destructive),
        ("destructive_ink", p.destructive_ink),
        ("note_bg", p.note_bg),
        ("code_bg", p.code_bg),
        ("fill_edge", p.fill_edge),
    ];
    div()
        .flex()
        .flex_col()
        .gap_6()
        .child(div().type_page_title().child(t(cx, "environment.title")))
        .child(
            row()
                .child(div().type_label().child(t(cx, "common.status")))
                .child(div().type_tag().child(tag_text("verified")))
                .child(div().text_sm().text_color(p.muted_foreground).child(tf(
                    cx,
                    "common.itemCount",
                    &[("count", 3.into())],
                ))),
        )
        .child(
            section("VJump Sans").children(weights.map(|(name, weight)| {
                div()
                    .font_weight(weight)
                    .child(format!("{name}  {SPECIMEN}"))
            })),
        )
        .child(
            section("VJump Mono").children(weights[..2].iter().map(|(name, weight)| {
                div()
                    .font_family(MONO_FONT)
                    .text_sm()
                    .font_weight(*weight)
                    .child(format!("{name}  {SPECIMEN}"))
            })),
        )
        .child(
            section("Paragraph").child(
                div()
                    .max_w(px(520.))
                    .text_sm()
                    .line_height(relative(1.65))
                    .child(t(cx, "settings.skipSecurityWarning")),
            ),
        )
        .child(
            section("Palette").child(row().children(swatches.map(|(name, color)| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w(px(104.))
                    .child(
                        div()
                            .h_10()
                            .rounded(px(10.))
                            .border_1()
                            .border_color(p.border)
                            .bg(color),
                    )
                    .child(div().text_xs().child(name))
            }))),
        )
}

fn controls_page(gallery: &Gallery, this: &Entity<Gallery>, cx: &App) -> Div {
    let variants = [
        ("default", ButtonVariant::Default),
        ("outline", ButtonVariant::Outline),
        ("secondary", ButtonVariant::Secondary),
        ("ghost", ButtonVariant::Ghost),
        ("destructive", ButtonVariant::Destructive),
        ("link", ButtonVariant::Link),
    ];
    let buttons = |disabled: bool| {
        row().children(variants.map(|(name, variant)| {
            Button::new((name, usize::from(disabled)))
                .variant(variant)
                .icon(Lucide::RefreshCw)
                .label(t(cx, "common.refresh"))
                .disabled(disabled)
        }))
    };
    let statuses = [
        "ready",
        "running",
        "completed",
        "verified",
        "queued",
        "downloading",
        "paused",
        "warning",
        "failed",
        "stopped",
        "skipped",
        "cancelled",
        "somethingElse",
    ];
    let toggle_variants = [ToggleVariant::Default, ToggleVariant::Outline];
    let toggle_sizes = [ToggleSize::Sm, ToggleSize::Default, ToggleSize::Lg];
    div()
        .flex()
        .flex_col()
        .gap_6()
        .child(
            section("Button")
                .child(buttons(false))
                .child(buttons(true))
                .child(
                    row()
                        .child(Button::new("xs").xs().label("xs").icon(Lucide::Plus))
                        .child(Button::new("sm").sm().label("sm").icon(Lucide::Plus))
                        .child(
                            Button::new("md")
                                .label("default")
                                .icon_end(Lucide::ChevronRight),
                        )
                        .child(Button::new("lg").lg().label("lg"))
                        .child(
                            Button::new("icon-xs")
                                .size(ButtonSize::IconXs)
                                .icon(Lucide::X),
                        )
                        .child(
                            Button::new("icon-sm")
                                .size(ButtonSize::IconSm)
                                .icon(Lucide::X),
                        )
                        .child(
                            Button::new("icon")
                                .size(ButtonSize::Icon)
                                .outline()
                                .icon(Lucide::Copy)
                                .tooltip(t(cx, "common.copy")),
                        )
                        .child(
                            Button::new("icon-lg")
                                .size(ButtonSize::IconLg)
                                .ghost()
                                .icon(Lucide::Settings),
                        )
                        .child(
                            Button::new("loading")
                                .loading(true)
                                .label(t(cx, "common.working")),
                        ),
                ),
        )
        .child(
            section("Toggle")
                .children(toggle_variants.map(|variant| {
                    row().children(toggle_sizes.into_iter().enumerate().flat_map(
                        |(index, size)| {
                            let id = if variant == ToggleVariant::Outline {
                                10 + index
                            } else {
                                index
                            };
                            [
                                Toggle::new(("toggle-off", id))
                                    .variant(variant)
                                    .size(size)
                                    .label(t(cx, "common.enabled")),
                                Toggle::new(("toggle-on", id))
                                    .variant(variant)
                                    .size(size)
                                    .icon(Lucide::Check)
                                    .label(t(cx, "common.enabled"))
                                    .pressed(gallery.pressed)
                                    .on_change({
                                        let this = this.clone();
                                        move |on, _, cx| {
                                            this.update(cx, |this, cx| {
                                                this.pressed = on;
                                                cx.notify();
                                            })
                                        }
                                    }),
                            ]
                        },
                    ))
                }))
                .child(
                    ToggleGroup::new("area")
                        .variant(ToggleVariant::Outline)
                        .item("input", t(cx, "gallery.area.input"))
                        .item("output", t(cx, "gallery.area.output"))
                        .item_disabled("other", t(cx, "common.unavailable"), true)
                        .value(gallery.area.clone())
                        .on_change(store(this, |g| &mut g.area)),
                ),
        )
        .child(
            section("Badge").child(
                row().children(
                    [
                        ("default", BadgeVariant::Default),
                        ("secondary", BadgeVariant::Secondary),
                        ("accent", BadgeVariant::Accent),
                        ("muted", BadgeVariant::Muted),
                        ("destructive", BadgeVariant::Destructive),
                        ("outline", BadgeVariant::Outline),
                        ("ghost", BadgeVariant::Ghost),
                        ("link", BadgeVariant::Link),
                    ]
                    .map(|(name, variant)| Badge::new(name).variant(variant).icon(Lucide::Check)),
                ),
            ),
        )
        .child(section("StatusBadge").child(row().children(statuses.map(StatusBadge::new))))
}

fn forms_page(gallery: &Gallery, this: &Entity<Gallery>, cx: &App) -> Div {
    let options = || {
        [
            SelectOption::new("name", t(cx, "common.name")),
            SelectOption::new("size", t(cx, "common.size")),
            SelectOption::new("date", t(cx, "library.modified")),
        ]
    };
    let set_checked = {
        let this = this.clone();
        move |checked: bool, _: &ClickEvent, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                this.checked = checked;
                cx.notify();
            })
        }
    };
    let pick = |value: &'static str| {
        let this = this.clone();
        move |_: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                this.source = value.into();
                cx.notify();
            })
        }
    };
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap_6()
        .child(
            div().w(px(420.)).child(
                FieldGroup::new()
                    .child(
                        Field::new()
                            .label(t(cx, "common.name"))
                            .description(t(cx, "downloads.linkHint"))
                            .child(TextInput::new(&gallery.name)),
                    )
                    .child(
                        Field::new()
                            .label(t(cx, "common.path"))
                            .child(TextInput::new(&gallery.frozen).disabled(true)),
                    )
                    .child(
                        Field::new()
                            .label(t(cx, "downloads.optionalFilename"))
                            .error(Some(t(cx, "common.requestError")))
                            .child(TextInput::new(&gallery.wrong).invalid(true)),
                    )
                    .child(
                        Field::new().label(t(cx, "library.sortBy")).child(
                            OptionsSelect::new("sort")
                                .options(options())
                                .value(gallery.choice.clone())
                                .on_change(store(this, |g| &mut g.choice)),
                        ),
                    )
                    .child(
                        row()
                            .child(
                                div().w(px(180.)).child(
                                    OptionsSelect::new("sort-sm")
                                        .size(SelectSize::Sm)
                                        .options(options())
                                        .value(gallery.choice.clone())
                                        .on_change(store(this, |g| &mut g.choice)),
                                ),
                            )
                            .child(
                                div().w(px(220.)).child(
                                    OptionsSelect::new("placeholder")
                                        .options(options())
                                        .placeholder(t(cx, "downloads.chooseFolder")),
                                ),
                            ),
                    )
                    .child(
                        OptionsSelect::new("disabled")
                            .options(options())
                            .value("name")
                            .disabled(true),
                    ),
            ),
        )
        .child(
            div().w(px(420.)).child(
                FieldGroup::new()
                    .child(
                        FieldSet::new()
                            .legend("Checkbox")
                            .child(
                                Checkbox::new("live")
                                    .label(t(cx, "common.enabled"))
                                    .checked(gallery.checked)
                                    .on_change(set_checked),
                            )
                            .child(Checkbox::new("off").label(t(cx, "common.disable")))
                            .child(
                                Checkbox::new("mixed")
                                    .label(t(cx, "common.selectAll"))
                                    .indeterminate(true),
                            )
                            .child(
                                Checkbox::new("invalid")
                                    .label(t(cx, "library.delete.acknowledge"))
                                    .invalid(true),
                            )
                            .child(
                                Checkbox::new("frozen")
                                    .label(t(cx, "common.disabled"))
                                    .checked(true)
                                    .disabled(true),
                            ),
                    )
                    .child(
                        FieldSet::new().legend(t(cx, "common.source")).child(
                            RadioGroup::new("source")
                                .child(
                                    Radio::new("registry")
                                        .label("Registry")
                                        .checked(gallery.source == "registry")
                                        .on_select(pick("registry")),
                                )
                                .child(
                                    Radio::new("git")
                                        .label("Git")
                                        .checked(gallery.source == "git")
                                        .on_select(pick("git")),
                                )
                                .child(Radio::new("zip").label("ZIP").disabled(true)),
                        ),
                    )
                    .child(
                        Field::new()
                            .horizontal()
                            .label(t(cx, "settings.skipSecurityConfirmations"))
                            .description(t(cx, "settings.dangerZone"))
                            .child(Checkbox::new("horizontal").checked(true)),
                    ),
            ),
        )
}

fn feedback_page(cx: &App) -> Div {
    let p = *cx.palette();
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap_6()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .w(px(540.))
                .child(
                    Card::new()
                        .title(t(cx, "environment.repair.title"))
                        .description(t(cx, "environment.repair.hint"))
                        .action(
                            Button::new("card-action")
                                .sm()
                                .outline()
                                .label(t(cx, "common.refresh")),
                        )
                        .child(div().text_sm().child(t(cx, "environment.description")))
                        .footer(Button::new("card-footer").label(t(cx, "common.continue")))
                        .footer_divider(),
                )
                .child(
                    Card::new()
                        .sm()
                        .title(t(cx, "overview.dataDirectory"))
                        .child(div().text_sm().child("C:\\Users\\example\\data")),
                )
                .child(
                    Alert::new()
                        .icon(Lucide::Info)
                        .title(t(cx, "library.watcher.title"))
                        .description(t(cx, "library.watcher.polling")),
                )
                .child(
                    Alert::destructive()
                        .icon(Lucide::TriangleAlert)
                        .title(t(cx, "library.locked.title"))
                        .description(t(cx, "library.locked.hint"))
                        .action(
                            Button::new("alert-action")
                                .xs()
                                .outline()
                                .label(t(cx, "common.retry")),
                        ),
                )
                .child(ErrorNotice::new("notice", t(cx, "library.scanFailed")).on_retry(|_, _| {})),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .w(px(540.))
                .child(
                    EmptyState::new(t(cx, "library.empty"))
                        .icon(Lucide::Boxes)
                        .description(t(cx, "library.emptyHint"))
                        .child(Button::new("empty-action").label(t(cx, "common.download"))),
                )
                .child(skeleton("skeleton-a").h_10().w_full())
                .child(skeleton("skeleton-b").h_4().w(px(280.)))
                .child(separator(cx))
                .child(Progress::new("p0", 0.))
                .child(Progress::new("p35", 35.))
                .child(Progress::new("p100", 100.))
                .child(row().child(spinner()).child(spinner().color(p.pink_ink)))
                .child(
                    div()
                        .h(px(160.))
                        .border_1()
                        .border_color(p.border)
                        .child(LoadingScreen),
                ),
        )
}

/// Feeds both logs `count` more lines.
fn feed(gallery: &Entity<Gallery>, count: usize, window: &mut Window, cx: &mut App) {
    gallery.update(cx, |this, cx| {
        for _ in 0..count {
            let number = this.line_source.len() + 1;
            let line = format!("appended line {number}: WARNING 50%");
            this.stream_source.push_str(&line);
            this.stream_source.push('\n');
            this.line_source.push(line);
        }
        let total = this.line_source.len() as u64;
        this.lines.update(cx, |log, cx| {
            log.set_lines(&this.line_source, Some(total), window, cx)
        });
        let end = this.stream_source.len() as u64;
        this.stream.update(cx, |log, cx| {
            log.set_stream(&this.stream_source, end, window, cx)
        });
    });
}

fn data_page(gallery: &Gallery, this: &Entity<Gallery>, cx: &App) -> Div {
    let feed_button = |id: &'static str, count: usize| {
        let this = this.clone();
        Button::new(id)
            .sm()
            .outline()
            .label(id)
            .on_click(move |_, window, cx| feed(&this, count, window, cx))
    };
    let columns: Rc<[Column]> = [
        Column::new(t(cx, "common.name")).grow(2.),
        Column::new(t(cx, "common.status")),
        Column::new(t(cx, "common.size")).width(px(140.)).end(),
    ]
    .into();
    let rows = [
        ("flux1-dev.safetensors", "verified", "23.8 GB"),
        ("โมเดล น้ำ ปิ้ง.safetensors", "downloading", "6.46 GB"),
        ("sdxl_vae.safetensors", "warning", "319 MB"),
        ("clip_l.safetensors", "failed", "235 MB"),
    ];
    div()
        .flex()
        .flex_col()
        .gap_6()
        .child(
            Table::new("models", &columns)
                .rows(
                    rows.into_iter()
                        .enumerate()
                        .map(|(index, (name, status, size))| {
                            TableRow::new(("model", index), &columns)
                                .selected(index == 2)
                                .cell(name)
                                .cell(StatusBadge::new(status))
                                .cell(size)
                        }),
                )
                .footer(
                    TableRow::new("total", &columns)
                        .cell(tf(cx, "common.itemCount", &[("count", 4.into())]))
                        .cell("")
                        .cell("30.8 GB"),
                )
                .caption(tf(cx, "common.itemCount", &[("count", 4.into())])),
        )
        .child(
            row()
                .child(feed_button("append", 1))
                .child(feed_button("flood", 1600)),
        )
        .child(gallery.lines.clone())
        .child(gallery.stream.clone())
}

fn open_dialog(window: &mut Window, cx: &mut App) {
    let title = t(cx, "library.rename.title");
    let hint = t(cx, "library.rename.hint");
    let name = cx.new(|cx| InputState::new(window, cx).default_value("flux1-dev"));
    dialogs::open(window, cx, move |dialog, _, cx| {
        dialog.title(title.clone()).child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .text_color(cx.palette().muted_foreground)
                        .child(hint.clone()),
                )
                .child(TextInput::new(&name)),
        )
    });
}

fn open_confirm(window: &mut Window, cx: &mut App) {
    let props = dialogs::ConfirmProps {
        title: t(cx, "downloads.removeTitle"),
        body: t(cx, "downloads.removeDescription"),
        confirm: t(cx, "downloads.remove"),
        destructive: true,
    };
    dialogs::confirm(window, cx, props, |window, cx| {
        toast::success(window, cx, t(cx, "common.done"));
    });
}

fn open_toasts(window: &mut Window, cx: &mut App) {
    toast::success(window, cx, t(cx, "runtime.diagnosticsCopied"));
    toast::error(window, cx, t(cx, "common.requestError"));
    toast::info(window, cx, t(cx, "downloads.alreadyDownloaded"));
}

fn overlays_page(cx: &App) -> Div {
    div().flex().flex_col().gap_6().child(
        section("Overlays").child(
            row()
                .child(
                    Button::new("open-dialog")
                        .label("Dialog")
                        .on_click(|_, window, cx| open_dialog(window, cx)),
                )
                .child(
                    Button::new("open-confirm")
                        .destructive()
                        .label("Confirm")
                        .on_click(|_, window, cx| open_confirm(window, cx)),
                )
                .child(
                    Button::new("open-toasts")
                        .outline()
                        .label("Toasts")
                        .on_click(|_, window, cx| open_toasts(window, cx)),
                )
                .child(
                    Button::new("tooltip")
                        .ghost()
                        .icon(Lucide::CircleHelp)
                        .tooltip(t(cx, "settings.skipSecurityWarning")),
                ),
        ),
    )
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let language = i18n::language(cx);
        let mode = theme::theme_setting(cx);
        let content = match self.page.as_ref() {
            "controls" => controls_page(self, &this, cx),
            "forms" => forms_page(self, &this, cx),
            "feedback" => feedback_page(cx),
            "data" => data_page(self, &this, cx),
            "overlays" => overlays_page(cx),
            _ => type_page(cx),
        };
        let pages = PAGES.iter().fold(
            ToggleGroup::new("page")
                .size(ToggleSize::Sm)
                .value(self.page.clone())
                .on_change(store(&this, |g| &mut g.page)),
            |group, page| group.item(*page, *page),
        );
        theme::body(cx)
            .flex()
            .flex_col()
            .child(
                row()
                    .justify_between()
                    .px_6()
                    .py_3()
                    .border_b_1()
                    .border_color(cx.palette().border)
                    .child(pages)
                    .child(
                        row()
                            .child(
                                ToggleGroup::new("theme")
                                    .size(ToggleSize::Sm)
                                    .variant(ToggleVariant::Outline)
                                    .item("light", "light")
                                    .item("dark", "dark")
                                    .value(mode.as_str())
                                    .on_change(|value, _, cx| {
                                        if let Some(setting) = ThemeSetting::parse(value) {
                                            theme::set_theme(setting, cx);
                                        }
                                    }),
                            )
                            .child(
                                ToggleGroup::new("language")
                                    .size(ToggleSize::Sm)
                                    .variant(ToggleVariant::Outline)
                                    .item("en", "en")
                                    .item("th", "th")
                                    .value(language.code())
                                    .on_change(|value, _, cx| {
                                        if let Some(language) = Language::from_code(value) {
                                            i18n::set_language(language, cx);
                                        }
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .id(ElementId::Name(self.page.clone()))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p_6()
                    .child(content),
            )
    }
}

/// The value after `--name` on the command line.
fn argument(name: &str) -> Option<String> {
    let mut args = std::env::args().skip_while(|arg| arg != name);
    args.nth(1)
}

fn main() {
    gpui_kit::application().with_assets(AppAssets).run(|cx| {
        init(cx);
        let setting = argument("--theme").and_then(|value| ThemeSetting::parse(&value));
        let language = argument("--lang").and_then(|value| Language::from_code(&value));
        if let Some(language) = language {
            i18n::set_language(language, cx);
        }
        let page: SharedString = argument("--page").unwrap_or_else(|| "type".into()).into();
        let open = argument("--open");
        // Appends to the logs later, to check that a selection survives.
        let feed_after: Option<u64> = argument("--feed-after").and_then(|value| value.parse().ok());
        let scroll: f32 = argument("--scroll")
            .and_then(|value| value.parse().ok())
            .unwrap_or(0.);
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("vjumpkung ComfyUI kit".into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::centered(None, size(px(1180.), px(860.)), cx)),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            match setting {
                Some(setting) => theme::set_theme(setting, cx),
                None => theme::follow_system(window),
            }
            let gallery = cx.new(|cx| Gallery::new(page, window, cx));
            if scroll > 0. {
                gallery
                    .read(cx)
                    .scroll
                    .set_offset(point(px(0.), px(-scroll)));
            }
            window.defer(cx, move |window, cx| match open.as_deref() {
                Some("dialog") => open_dialog(window, cx),
                Some("confirm") => open_confirm(window, cx),
                Some("toast") => open_toasts(window, cx),
                _ => {}
            });
            if let Some(delay) = feed_after {
                let gallery = gallery.clone();
                window
                    .spawn(cx, async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(delay))
                            .await;
                        cx.update(|window, cx| feed(&gallery, 3, window, cx))
                    })
                    .detach();
            }
            gallery
        })
        .detach_and_log_err(cx);
    });
}
