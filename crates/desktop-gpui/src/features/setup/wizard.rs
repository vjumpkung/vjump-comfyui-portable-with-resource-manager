//! `setup-wizard.tsx`: the choices, the queries behind them and the request they make.

use super::*;
use PythonSourceKindDto as Kind;
use SetupModeDto as Mode;
use ValidationTargetDto as Target;

mod steps;
#[cfg(test)]
mod tests;

const STAGES: [&str; 6] = [
    "setup.installRoot",
    "setup.hardware",
    "setup.pythonSource",
    "setup.profile",
    "setup.options",
    "setup.review",
];

fn draft(raw: Option<&str>) -> Value {
    raw.and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(|v| v.get("version") == Some(&json!(1)))
        .unwrap_or_default()
}

fn comfy_source(d: &Value) -> &'static str {
    match d["comfySource"].as_str() {
        Some("tag") => "tag",
        Some("master") => "master",
        Some("latest") => "latest",
        _ if d["useTag"] == true => "tag",
        _ => "latest",
    }
}

fn minor(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

fn change(ids: &mut Vec<String>, id: &str, yes: bool) {
    ids.retain(|v| v != id);
    if yes {
        ids.push(id.into())
    }
}

/// The hardware and profile queries, which run from the second step on.
#[derive(Default)]
struct Probe {
    /// The install root and validated venv the answers belong to.
    key: Option<(String, Option<String>)>,
    /// A newer request wins.
    request: u64,
    fetching: bool,
    hardware: Option<HardwareDto>,
    hardware_error: Option<IpcError>,
    profiles: Option<Vec<ProfileDto>>,
    profiles_error: Option<IpcError>,
}

impl Probe {
    fn loaded(
        &mut self,
        request: u64,
        hardware: Result<HardwareDto, IpcError>,
        profiles: Result<Vec<ProfileDto>, IpcError>,
    ) {
        if request != self.request {
            return;
        }
        self.fetching = false;
        // A failed refetch keeps what an earlier one read.
        match hardware {
            Ok(hardware) => {
                self.hardware = Some(hardware);
                self.hardware_error = None;
            }
            Err(error) => self.hardware_error = Some(error),
        }
        match profiles {
            Ok(mut profiles) => {
                // Recommended first; the sort is stable, so the backend order is kept otherwise.
                profiles.sort_by_key(|p| !p.recommended);
                self.profiles = Some(profiles);
                self.profiles_error = None;
            }
            Err(error) => self.profiles_error = Some(error),
        }
    }
}

pub struct SetupWizard {
    props: SetupWizardProps,
    mode: Mode,
    stage: usize,
    run: Entity<Run>,
    dismissed: Option<String>,
    root: Entity<InputState>,
    path: Entity<InputState>,
    tag: Entity<InputState>,
    source: Kind,
    /// The last validation and the source it ran on; its report shows while both agree.
    validated: Option<(PythonSourceDto, PythonValidationDto)>,
    validating: bool,
    validate_error: Option<IpcError>,
    adopt: bool,
    profile: String,
    defaults: String,
    accelerators: Vec<String>,
    nodes: Vec<String>,
    expanded: Vec<String>,
    manager: bool,
    clean: bool,
    comfy: &'static str,
    probe: Probe,
    catalog: Option<Vec<CuratedNodeDto>>,
    catalog_error: Option<IpcError>,
    catalog_request: u64,
    saving: bool,
    saved: bool,
    root_error: Option<IpcError>,
    restarting: bool,
    restart_error: Option<IpcError>,
    browsing: bool,
    browse_error: Option<IpcError>,
}

impl SetupWizard {
    pub fn new(props: SetupWizardProps, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = SetupStatusStore::acquire(cx);
        SettingsStore::acquire(cx);
        let s = status(cx);
        let (mode, resume) = props.mode_and_resume(&s);
        let d = draft(s.draft.as_deref());
        let (source, path) = match mode {
            Mode::SwitchVenv => (Kind::CustomVenv, String::new()),
            Mode::ChangeTorch => (
                s.active_env.as_ref().map_or(Kind::Managed, |e| e.source),
                String::new(),
            ),
            Mode::FirstRun => match serde_json::from_value(d["pythonSource"].clone()).ok() {
                Some(PythonSourceDto::CustomVenv { path }) => (Kind::CustomVenv, path),
                Some(PythonSourceDto::CustomInterpreter { path }) => {
                    (Kind::CustomInterpreter, path)
                }
                _ => (Kind::Managed, String::new()),
            },
            _ => (Kind::Managed, String::new()),
        };
        let root = cx.new(|cx| InputState::new(w, cx).default_value(s.install_root));
        let tag = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("v…")
                .default_value(d["tag"].as_str().unwrap_or_default().to_owned())
        });
        let path = cx.new(|cx| InputState::new(w, cx).default_value(path));
        for input in [&root, &tag] {
            cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify())
                .detach()
        }
        cx.subscribe(&path, |v, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                v.adopt = false;
                v.sync_probe(cx);
                cx.notify()
            }
        })
        .detach();
        let weak = cx.weak_entity();
        let done = Rc::new(move |w: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |v, cx| v.done(w, cx));
        });
        let run = Run::create(
            props.refresh.clone(),
            props.render_curated_review.clone(),
            Some(done),
            s.run.filter(|_| resume).map(|r| r.id),
            w,
            cx,
        );
        cx.observe(&store, |v, _, cx| v.sync(cx)).detach();
        let default_profile = s
            .active_env
            .filter(|_| matches!(mode, Mode::ChangeTorch | Mode::Repair))
            .map(|e| e.profile_id)
            .unwrap_or_default();
        let mut v = Self {
            props,
            mode,
            stage: usize::from(mode != Mode::FirstRun),
            run,
            dismissed: None,
            root,
            path,
            tag,
            source,
            validated: None,
            validating: false,
            validate_error: None,
            adopt: false,
            profile: d["profileId"]
                .as_str()
                .map_or(default_profile, str::to_owned),
            defaults: String::new(),
            accelerators: vec![],
            nodes: vec![],
            expanded: vec![],
            manager: d["installManager"]
                .as_bool()
                .unwrap_or(mode == Mode::FirstRun),
            clean: d["cleanCache"].as_bool().unwrap_or(false),
            comfy: comfy_source(&d),
            probe: Probe::default(),
            catalog: None,
            catalog_error: None,
            catalog_request: 0,
            saving: false,
            saved: false,
            root_error: None,
            restarting: false,
            restart_error: None,
            browsing: false,
            browse_error: None,
        };
        if !resume {
            if mode == Mode::FirstRun {
                v.load_catalog(cx)
            }
            v.sync_probe(cx);
        }
        v
    }

    /// Picks up a run the status reports while the wizard shows.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let s = status(cx);
        let (mode, resume) = self.props.mode_and_resume(&s);
        if self.run.read(cx).id.is_none()
            && resume
            && let Some(run) = s.run
            && self.dismissed.as_ref() != Some(&run.id)
        {
            self.mode = mode;
            self.run.update(cx, |view, cx| {
                view.id = Some(run.id);
                cx.notify()
            })
        }
        self.sync_probe(cx);
        cx.notify()
    }

    /// Leaves the run view.
    fn done(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let s = status(cx);
        if s.active_env.is_some() {
            return (self.props.on_close)(w, cx);
        }
        self.dismissed = s.run.map(|r| r.id);
        self.run.update(cx, |run, cx| {
            run.reset();
            cx.notify()
        });
        self.stage = 1;
        self.sync_probe(cx);
        if !self.probe.fetching {
            self.fetch_probe(cx)
        }
        if self.mode == Mode::FirstRun {
            self.load_catalog(cx)
        }
        cx.notify()
    }

    fn load_catalog(&mut self, cx: &mut Context<Self>) {
        self.catalog_error = None;
        self.catalog_request += 1;
        let request = self.catalog_request;
        let task = Backend::call(
            cx,
            |s| async move { env::setup_list_curated_nodes(&s).await },
        );
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                if v.catalog_request != request {
                    return;
                }
                match result {
                    Ok(nodes) => {
                        // The list is offered unticked; only still available ticks survive.
                        v.nodes.retain(|id| {
                            nodes.iter().any(|n| &n.id == id && n.unavailable.is_none())
                        });
                        v.catalog = Some(nodes)
                    }
                    Err(e) => v.catalog_error = Some(e),
                }
                cx.notify()
            });
        })
        .detach()
    }

    /// Fetches again when the queries' inputs changed, dropping the old answers.
    fn sync_probe(&mut self, cx: &mut Context<Self>) {
        if self.stage == 0 || self.run.read(cx).id.is_some() {
            return;
        }
        let venv = self
            .report(cx)
            .filter(|_| self.source == Kind::CustomVenv)
            .map(|r| r.resolved_path.clone());
        let key = (status(cx).install_root, venv);
        if self.probe.key.as_ref() == Some(&key) {
            return;
        }
        self.probe = Probe {
            key: Some(key),
            request: self.probe.request,
            ..Probe::default()
        };
        self.fetch_probe(cx)
    }

    fn fetch_probe(&mut self, cx: &mut Context<Self>) {
        self.probe.request += 1;
        self.probe.fetching = true;
        let request = self.probe.request;
        let venv = self.probe.key.as_ref().and_then(|key| key.1.clone());
        let task = Backend::call(cx, move |s| async move {
            let hardware = env::setup_detect_hardware(&s, None, venv.clone()).await;
            let profiles = env::setup_list_profiles(&s, None, venv).await;
            Ok((hardware, profiles))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                match result {
                    Ok((hardware, profiles)) => v.probe.loaded(request, hardware, profiles),
                    Err(e) => v.probe.loaded(request, Err(e.clone()), Err(e)),
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }

    fn perform<T: Send + 'static>(
        &mut self,
        task: gpui_kit::Task<Result<T, IpcError>>,
        w: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self, Result<T, IpcError>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.notify();
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |v, w, cx| {
                apply(v, result, w, cx);
                cx.notify()
            });
        })
        .detach()
    }

    fn python(&self, cx: &App) -> PythonSourceDto {
        let path = self.path.read(cx).value().to_string();
        match self.source {
            Kind::Managed => PythonSourceDto::Managed,
            Kind::CustomVenv => PythonSourceDto::CustomVenv { path },
            Kind::CustomInterpreter => PythonSourceDto::CustomInterpreter { path },
        }
    }

    /// The validation of exactly the source now chosen.
    fn report(&self, cx: &App) -> Option<&PythonValidationDto> {
        let current = self.python(cx);
        self.validated
            .as_ref()
            .filter(|(source, _)| *source == current)
            .map(|(_, report)| report)
    }

    fn choose_source(&mut self, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.source = match value {
            "venv" => Kind::CustomVenv,
            "interpreter" => Kind::CustomInterpreter,
            _ => Kind::Managed,
        };
        self.path.update(cx, |i, cx| i.set_value("", w, cx));
        self.adopt = false;
        self.sync_probe(cx);
        cx.notify()
    }

    fn validate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let source = self.python(cx);
        self.validated = None;
        self.validate_error = None;
        self.validating = true;
        self.adopt = false;
        let request = source.clone();
        let task = Backend::call(cx, move |s| async move {
            env::setup_validate_python(&s, request).await
        });
        self.perform(task, w, cx, |v, result, _, cx| {
            v.validating = false;
            match result {
                Ok(report) => {
                    v.validated = Some((source, report));
                    v.sync_probe(cx)
                }
                Err(e) => v.validate_error = Some(e),
            }
        })
    }

    fn browse(&mut self, root: bool, w: &mut Window, cx: &mut Context<Self>) {
        let file = !root && self.source == Kind::CustomInterpreter;
        let title = Some(without_breaks(&t(
            cx,
            if root {
                "setup.chooseRoot"
            } else if file {
                "setup.chooseInterpreter"
            } else {
                "setup.chooseVenv"
            },
        )));
        self.browsing = true;
        self.browse_error = None;
        let task = Backend::call(cx, move |s| async move {
            if file {
                env::pick_file(&s, title, vec![]).await
            } else {
                env::pick_folder(&s, title).await
            }
        });
        self.perform(task, w, cx, move |v, result, w, cx| {
            v.browsing = false;
            match result {
                Ok(Some(path)) if root => v.root.update(cx, |i, cx| i.set_value(path, w, cx)),
                Ok(Some(path)) if v.source != Kind::Managed => {
                    v.adopt = false;
                    v.path.update(cx, |i, cx| i.set_value(path, w, cx));
                    v.sync_probe(cx)
                }
                Ok(_) => {}
                Err(e) => v.browse_error = Some(e),
            }
        })
    }

    fn save_root(&mut self, root: String, w: &mut Window, cx: &mut Context<Self>) {
        let draft = json!({
            "version": 1,
            "pythonSource": self.python(cx),
            "profileId": self.profile,
            "tag": self.tag.read(cx).value().to_string(),
            "comfySource": self.comfy,
            "installManager": self.manager,
            "cleanCache": self.clean,
        })
        .to_string();
        self.saving = true;
        self.root_error = None;
        let task = Backend::call(cx, move |s| async move {
            env::setup_select_root(&s, root, Some(draft)).await
        });
        self.perform(task, w, cx, |v, result, _, _| {
            v.saving = false;
            match result {
                Ok(_) => v.saved = true,
                Err(e) => v.root_error = Some(e),
            }
        })
    }

    fn restart(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.restarting = true;
        self.restart_error = None;
        let task = Backend::call(cx, |s| async move { env::setup_restart(&s).await });
        self.perform(task, w, cx, |v, result, _, _| {
            if let Err(e) = result {
                v.restarting = false;
                v.restart_error = Some(e)
            }
        })
    }

    fn reasons(&self, p: &ProfileDto, s: &SetupStatusDto, cx: &App) -> Vec<String> {
        let mut reasons = p
            .reasons
            .iter()
            .map(|r| r.message.clone())
            .collect::<Vec<_>>();
        if !p.enabled && reasons.is_empty() {
            reasons.push(t(cx, "setup.profileUnavailable").to_string())
        }
        if let Some(e) = &s.active_env {
            let same = minor(&e.python_version) == minor(&p.python);
            if !same && matches!(self.mode, Mode::Repair | Mode::ChangeTorch) {
                reasons.push(t(cx, "setup.profilePythonRequired").to_string())
            }
            if same && self.mode == Mode::ChangePython {
                reasons.push(t(cx, "setup.profileDifferentPython").to_string())
            }
        }
        if let Some(r) = self.report(cx) {
            if let Some(ver) = &r.python_version
                && r.target != Target::EmptyFolder
                && minor(ver) != minor(&p.python)
            {
                reasons.push(
                    tf(
                        cx,
                        "setup.validatedInterpreter",
                        &[("version", TranslationValue::from(minor(ver)))],
                    )
                    .to_string(),
                )
            }
            if r.checks
                .iter()
                .any(|c| !c.passed && c.blocks.contains(&BlockedFeatureDto::Triton))
            {
                reasons.push(t(cx, "setup.profileTritonRequired").to_string())
            }
        }
        reasons
    }

    /// The picked profile, else the recommended eligible one, else an eligible GPU one.
    fn chosen(&self, s: &SetupStatusDto, cx: &App) -> Option<&ProfileDto> {
        let offers = self.probe.profiles.as_deref().unwrap_or_default();
        let eligible = || offers.iter().filter(|p| self.reasons(p, s, cx).is_empty());
        offers
            .iter()
            .find(|p| p.id == self.profile)
            .or_else(|| eligible().find(|p| p.recommended))
            .or_else(|| eligible().find(|p| p.torch.cuda != "cpu"))
    }

    fn python_ok(&self, cx: &App) -> bool {
        self.source == Kind::Managed
            || self
                .report(cx)
                .is_some_and(|r| r.usable && (r.target != Target::ExistingVenv || self.adopt))
    }

    fn options_ok(&self, cx: &App) -> bool {
        self.mode != Mode::FirstRun
            || (self.comfy != "tag" || !self.tag.read(cx).value().trim().is_empty())
                && self.catalog.is_some()
                && self.catalog_error.is_none()
    }

    /// Only a first run carries the review step's consent.
    fn third_party_consent(&self) -> bool {
        self.mode == Mode::FirstRun && (self.manager || !self.nodes.is_empty())
    }

    fn request(&self, p: &ProfileDto, cx: &App) -> SetupRequestDto {
        let first = self.mode == Mode::FirstRun;
        SetupRequestDto {
            mode: self.mode,
            python_source: self.python(cx),
            profile_id: p.id.clone(),
            comfyui_ref: if !first {
                ComfyRefDto::KeepCurrent
            } else {
                match self.comfy {
                    "tag" => ComfyRefDto::Tag {
                        value: self.tag.read(cx).value().trim().into(),
                    },
                    "master" => ComfyRefDto::Branch {
                        value: "master".into(),
                    },
                    _ => ComfyRefDto::Latest,
                }
            },
            install_manager: self.manager,
            accelerators: if self.mode == Mode::Repair {
                vec![]
            } else {
                self.accelerators.clone()
            },
            curated_nodes: if first { self.nodes.clone() } else { vec![] },
            clean_cache: self.clean,
            confirm_adopted_changes: self.adopt,
            allow_source_builds: false,
            third_party_consent: self.third_party_consent(),
        }
    }

    /// Ticks the chosen profile's default accelerators whenever the choice changes.
    fn sync_defaults(&mut self, s: &SetupStatusDto, cx: &App) {
        let Some(p) = self.chosen(s, cx).filter(|p| p.id != self.defaults) else {
            return;
        };
        let ids = p
            .accelerators
            .iter()
            .filter(|a| a.default_selected)
            .map(|a| a.id.clone())
            .collect();
        self.defaults = p.id.clone();
        self.accelerators = ids;
    }

    fn advance(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let s = status(cx);
        match self.stage {
            0 => {
                let root = self.root.read(cx).value().trim().to_string();
                if root != s.install_root {
                    return self.save_root(root, w, cx);
                }
                self.stage = 1;
            }
            5 => {
                if let Some(p) = self.chosen(&s, cx) {
                    let request = self.request(p, cx);
                    self.run
                        .update(cx, |r, cx| r.start(SetupActionDto::New { request }, w, cx))
                }
                return;
            }
            _ => self.stage += 1,
        }
        self.sync_probe(cx);
        cx.notify()
    }
}

impl Render for SetupWizard {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = status(cx);
        let heading = div().type_page_title().child(t(cx, mode_title(self.mode)));
        if self.run.read(cx).id.is_some() {
            return column().gap_6().child(heading).child(self.run.clone());
        }
        self.sync_defaults(&s, cx);
        let chosen = self.chosen(&s, cx);
        let profile_ok = chosen.is_some_and(|p| self.reasons(p, &s, cx).is_empty());
        let first = self.mode == Mode::FirstRun;
        let python_ok = self.python_ok(cx);
        let options_ok = self.options_ok(cx);
        let ready = profile_ok && python_ok && options_ok && !self.probe.fetching;
        let root = self.root.read(cx).value();
        let starting = self.run.read(cx).pending;
        let enabled = match self.stage {
            0 => {
                !root.trim().is_empty()
                    && !Stores::global(cx).settings.read(cx).saving()
                    && !self.saving
                    && !self.saved
                    && !self.browsing
            }
            1 => self.probe.hardware.is_some(),
            2 => python_ok,
            3 => profile_ok,
            4 => options_ok,
            _ => ready && !starting,
        };
        let next_label = match self.stage {
            0 if self.saving => "setup.savingRoot",
            0 if root.trim() != s.install_root => "setup.saveRoot",
            5 if starting => "setup.registering",
            5 => "setup.start",
            _ => "common.continue",
        };

        let stages = div()
            .id("setup-stages")
            .role(Role::List)
            .aria_label(without_breaks(&t(cx, "setup.stages")))
            .flex()
            .flex_wrap()
            .gap_3()
            .children(STAGES.iter().enumerate().map(|(i, key)| {
                let text = format!("{}. {}", i + 1, t(cx, key));
                let current = self.stage == i;
                // The list item is a 24px text line with the badge at its foot.
                div()
                    .id(("setup-stage", i))
                    .role(Role::ListItem)
                    .aria_label(without_breaks(&text))
                    .aria_selected(current)
                    .flex()
                    .items_end()
                    .h(px(25.))
                    .child(Badge::new(text).variant(if current {
                        BadgeVariant::Secondary
                    } else {
                        BadgeVariant::Outline
                    }))
            }));
        let header = column().gap_2().child(heading).child(
            div()
                .text_size(px(15.))
                .line_height(relative(1.65))
                .text_color(cx.palette().muted_foreground)
                .child(t(cx, "setup.intro")),
        );
        let mut view = column()
            .gap_6()
            .max_w(px(1024.))
            .mx_auto()
            .child(header)
            .child(stages);
        if !first {
            view = view.child(
                Alert::new()
                    .icon(Lucide::Info)
                    .title(t(cx, "setup.preserveTitle"))
                    .description(t(cx, "setup.preserveDescription")),
            )
        }

        let mut content = match self.stage {
            0 => self.root_step(&s, w, cx),
            1 => self.hardware_step(cx),
            2 => self.python_step(cx),
            3 => self.profile_step(&s, cx),
            4 => self.options_step(chosen, cx),
            _ => self.review_step(&s, chosen, ready, cx),
        };
        if let Some(e) = &self.browse_error {
            content.push(notice("setup-picker-error", e, cx).into_any_element())
        }

        let back = div()
            .flex()
            .gap_2()
            .when(self.stage > usize::from(!first), |this| {
                this.child(
                    Button::new("setup-back")
                        .outline()
                        .label(t(cx, "common.back"))
                        .disabled(starting)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.stage -= 1;
                            v.sync_probe(cx);
                            cx.notify()
                        })),
                )
            })
            .when(s.active_env.is_some(), |this| {
                this.child(
                    action(
                        "setup-cancel",
                        t(cx, "common.cancel"),
                        self.props.on_close.clone(),
                    )
                    .ghost()
                    .disabled(starting),
                )
            });
        let footer = div()
            .flex()
            .flex_1()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .child(back)
            .child(
                Button::new("setup-next")
                    .label(t(cx, next_label))
                    .disabled(!enabled)
                    .on_click(cx.listener(|v, _, w, cx| v.advance(w, cx))),
            );
        view.child(
            Card::new()
                .title(t(cx, STAGES[self.stage]))
                .description(tf(
                    cx,
                    "setup.stepOf",
                    &[
                        ("n", TranslationValue::from(self.stage + 1)),
                        ("total", TranslationValue::from(STAGES.len())),
                    ],
                ))
                .children(content)
                .footer(footer),
        )
    }
}
