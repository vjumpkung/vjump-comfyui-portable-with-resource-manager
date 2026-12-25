//! The content of the six steps, one function per `stage` block of `setup-wizard.tsx`.
//! Each returns the children of the card content.

use super::*;

// Display only: the backend resolves and installs the real Manager source.
const MANAGER_SOURCE: &str = "https://github.com/Comfy-Org/ComfyUI-Manager";

fn path_row(input: TextInput, browse: Button) -> Div {
    div()
        .flex()
        .gap_2()
        .w_full()
        .child(input.flex_1().min_w_0().font_family(MONO_FONT))
        .child(browse)
}

impl SetupWizard {
    /// A listener that changes the wizard, for controls that report a new value.
    fn toggle(
        cx: &Context<Self>,
        apply: impl Fn(&mut Self, bool) + 'static,
    ) -> impl Fn(bool, &mut Window, &mut App) + Clone + 'static {
        let weak = cx.weak_entity();
        let apply = Rc::new(apply);
        move |yes, _, cx| {
            let _ = weak.update(cx, |v, cx| {
                apply(v, yes);
                cx.notify()
            });
        }
    }

    fn browse_button(&self, id: &'static str, root: bool, cx: &Context<Self>) -> Button {
        Button::new(id)
            .outline()
            .label(t(cx, "common.browse"))
            .on_click(cx.listener(move |v, _, w, cx| v.browse(root, w, cx)))
    }

    pub(super) fn root_step(
        &self,
        s: &SetupStatusDto,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let debug = s.root_source == RootSourceDto::DebugOverride;
        let locked = debug || self.saved;
        let label = t(cx, "setup.installRoot");
        let language = (self.props.language_control)(self.saving || self.saved, w, cx);
        let input = TextInput::new(&self.root)
            .accessibility_label(without_breaks(&label))
            .disabled(locked);
        let browse = self
            .browse_button("setup-browse-root", true, cx)
            .icon(Lucide::FolderOpen)
            .disabled(locked || self.browsing);
        let mut group = field_group().child(language).child(
            field()
                .child(field_label(label).when(debug, |this| this.opacity(0.5)))
                .child(path_row(input, browse))
                .child(description(t(cx, "setup.rootHint"), cx)),
        );
        if debug {
            group = group.child(div().child(t(cx, "setup.debugRootHint")))
        }
        if self.saved {
            let root = self.root.read(cx).value().trim().to_string();
            let label = t(
                cx,
                if self.restarting {
                    "setup.restarting"
                } else {
                    "setup.restartNow"
                },
            );
            group = group.child(
                Alert::new()
                    .icon(Lucide::Check)
                    .title(t(cx, "setup.restartRequired"))
                    .description(tf(
                        cx,
                        "setup.rootRestartHint",
                        &[("root", TranslationValue::from(root))],
                    ))
                    .child(
                        div().flex().mt(px(10.)).child(
                            Button::new("setup-restart")
                                .sm()
                                .label(label)
                                .disabled(self.restarting)
                                .on_click(cx.listener(|v, _, w, cx| v.restart(w, cx))),
                        ),
                    ),
            )
        }
        if let Some(e) = &self.restart_error {
            group = group.child(notice("setup-restart-error", e, cx))
        }
        if let Some(e) = &self.root_error {
            group = group.child(notice("setup-root-error", e, cx))
        }
        vec![group.into_any_element()]
    }

    pub(super) fn hardware_step(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let probe = &self.probe;
        let mut out = Vec::new();
        if probe.hardware.is_none() && probe.hardware_error.is_none() {
            out.push(
                skeleton("setup-hardware-loading")
                    .w_full()
                    .h(px(128.))
                    .into_any_element(),
            )
        }
        if let Some(e) = &probe.hardware_error {
            out.push(self.probe_notice("setup-hardware-error", e, cx))
        }
        let Some(h) = &probe.hardware else {
            return out;
        };
        let unknown = t(cx, "common.unknownValue");
        let os = match h.os {
            OsDto::Windows => "windows",
            OsDto::Linux => "linux",
        };
        let mut terms = vec![
            term(
                t(cx, "setup.platform"),
                mono_text(format!("{os} · {}", h.os_version)),
                cx,
            ),
            term(
                t(cx, "setup.nvidiaDetection"),
                value_text(t(
                    cx,
                    match h.gpu_status {
                        GpuStatusDto::Unavailable => "setup.probeUnavailable",
                        GpuStatusDto::NoNvidiaGpu => "setup.noNvidia",
                        GpuStatusDto::Detected => "setup.detected",
                    },
                )),
                cx,
            ),
            term(
                t(cx, "setup.driverCuda"),
                mono_text(format!(
                    "{} / {}",
                    h.driver_version.as_deref().unwrap_or(&unknown),
                    h.driver_cuda.as_deref().unwrap_or(&unknown)
                )),
                cx,
            ),
            term(
                t(cx, "setup.installFree"),
                value_text(bytes(cx, h.install_volume_free_bytes)),
                cx,
            ),
        ];
        if h.env_on_separate_volume {
            terms.push(term(
                t(cx, "setup.environmentFree"),
                value_text(bytes(cx, h.env_volume_free_bytes)),
                cx,
            ))
        }
        if h.os == OsDto::Windows {
            terms.push(term(
                t(cx, "setup.longPaths"),
                value_text(t(
                    cx,
                    match h.long_paths_enabled {
                        None => "common.unknownValue",
                        Some(true) => "common.enabled",
                        Some(false) => "setup.longPathsDisabled",
                    },
                )),
                cx,
            ))
        }
        out.push(term_grid(terms).into_any_element());
        out.push(
            column()
                .gap_2()
                .children(h.gpus.iter().map(|g| {
                    let capability = g.compute_capability.clone().map_or_else(
                        || t(cx, "common.unknownLowercase").to_string(),
                        |c| c.to_string(),
                    );
                    let vram = g.vram_mib.map_or_else(
                        || t(cx, "setup.unknownVram").to_string(),
                        |v| format!("{v} MiB VRAM"),
                    );
                    div().text_xs().line_height(px(16.)).child(format!(
                        "GPU {}: {} · CC {capability} · {vram}",
                        g.index, g.name
                    ))
                }))
                .into_any_element(),
        );
        out.push(
            description(t(cx, "setup.hardwareHint"), cx)
                .line_height(px(20.))
                .into_any_element(),
        );
        out.push(
            Button::new("setup-probe")
                .outline()
                .icon(Lucide::RefreshCw)
                .label(t(cx, "setup.checkHardware"))
                .disabled(probe.fetching)
                .on_click(cx.listener(|v, _, _, cx| v.fetch_probe(cx)))
                .into_any_element(),
        );
        out
    }

    fn probe_notice(&self, id: &'static str, e: &IpcError, cx: &Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        notice(id, e, cx)
            .on_retry(move |_, cx| {
                let _ = weak.update(cx, |v, cx| v.fetch_probe(cx));
            })
            .into_any_element()
    }

    pub(super) fn python_step(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let locked = self.mode == Mode::ChangeTorch;
        let only_venv = self.mode == Mode::SwitchVenv;
        let mut hint = t(cx, "setup.pythonSourceHint").to_string();
        if locked {
            hint.push_str(&t(cx, "setup.sourceLockedHint"))
        }
        let mut group = field_group().child(
            field()
                .child(field_label(t(cx, "setup.pythonSource")))
                .child(
                    ToggleGroup::new("python-source")
                        .variant(ToggleVariant::Outline)
                        .value(match self.source {
                            Kind::Managed => "managed",
                            Kind::CustomVenv => "venv",
                            Kind::CustomInterpreter => "interpreter",
                        })
                        .item_disabled(
                            "managed",
                            t(cx, "setup.appManaged"),
                            only_venv || locked && self.source != Kind::Managed,
                        )
                        .item_disabled(
                            "venv",
                            t(cx, "setup.customVenv"),
                            locked && self.source != Kind::CustomVenv,
                        )
                        .item_disabled(
                            "interpreter",
                            t(cx, "setup.customInterpreter"),
                            only_venv || locked && self.source != Kind::CustomInterpreter,
                        )
                        .on_change(cx.listener(|v, value: &SharedString, w, cx| {
                            v.choose_source(value, w, cx)
                        })),
                )
                .child(description(hint, cx)),
        );
        if self.source == Kind::Managed {
            return vec![group.into_any_element()];
        }
        let report = self.report(cx);
        let invalid = report.is_some_and(|r| !r.usable);
        let label = t(
            cx,
            if self.source == Kind::CustomVenv {
                "setup.venvFolder"
            } else {
                "setup.pythonExecutable"
            },
        );
        let input = TextInput::new(&self.path)
            .accessibility_label(without_breaks(&label))
            .invalid(invalid);
        let browse = self
            .browse_button("setup-browse-python", false, cx)
            .disabled(self.browsing);
        group = group
            .child(
                field()
                    .child(field_label(label).when(invalid, |this| {
                        this.text_color(cx.palette().destructive_ink)
                    }))
                    .child(path_row(input, browse)),
            )
            .child(
                Button::new("setup-validate")
                    .outline()
                    .w_full()
                    .disabled(self.validating || self.path.read(cx).value().trim().is_empty())
                    .label(t(
                        cx,
                        if self.validating {
                            "setup.validating"
                        } else {
                            "setup.validatePython"
                        },
                    ))
                    .on_click(cx.listener(|v, _, w, cx| v.validate(w, cx))),
            );
        if let Some(e) = &self.validate_error {
            group = group.child(notice("setup-validate-error", e, cx))
        }
        let Some(r) = report else {
            return vec![group.into_any_element()];
        };
        let target = t(
            cx,
            match r.target {
                Target::EmptyFolder => "setup.validationTarget.emptyFolder",
                Target::ExistingVenv => "setup.validationTarget.existingVenv",
                Target::Interpreter => "setup.validationTarget.interpreter",
                Target::Rejected => "setup.validationTarget.rejected",
            },
        );
        let version = r
            .python_version
            .clone()
            .unwrap_or_else(|| t(cx, "setup.notCreated").to_string());
        group = group
            .child(
                mono_text(format!("{} · Python {version} · {target}", r.resolved_path))
                    .text_xs()
                    .line_height(px(16.)),
            )
            .child(column().gap_2().children(r.checks.iter().map(|c| {
                let mut detail = c.detail.clone();
                if !c.passed && !c.blocks.is_empty() {
                    let blocks = c
                        .blocks
                        .iter()
                        .map(|b| match b {
                            BlockedFeatureDto::Setup => "setup",
                            BlockedFeatureDto::Triton => "triton",
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    detail.push_str(&tf(
                        cx,
                        "setup.blocks",
                        &[("blocks", TranslationValue::from(blocks))],
                    ))
                }
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(StatusBadge::new(if c.passed {
                        "verified"
                    } else {
                        "failed"
                    }))
                    .child(div().flex_1().min_w_0().child(detail))
            })));
        if r.target == Target::ExistingVenv {
            let approval = tf(
                cx,
                "setup.approveAdopted",
                &[("path", TranslationValue::from(&r.resolved_path))],
            );
            group = group.child(
                column()
                    .gap_6()
                    .child(legend_block(
                        t(cx, "setup.adoptConsent"),
                        Some(t(cx, "setup.adoptHint")),
                        cx,
                    ))
                    .child(check_row(
                        "adopt-consent",
                        approval,
                        self.adopt,
                        false,
                        Self::toggle(cx, |v, yes| v.adopt = yes),
                    )),
            )
        }
        vec![group.into_any_element()]
    }

    fn profile_field(
        &self,
        p: &ProfileDto,
        s: &SetupStatusDto,
        checked: bool,
        cx: &Context<Self>,
    ) -> Div {
        let reasons = self.reasons(p, s, cx);
        let disabled = !reasons.is_empty();
        let weak = cx.weak_entity();
        let id = p.id.clone();
        let mut radio = Radio::new(SharedString::from(format!("profile-{id}")))
            .label(p.label.clone())
            .disabled(disabled)
            .checked(checked)
            .on_select(move |_, cx| {
                let _ = weak.update(cx, |v, cx| {
                    v.profile = id.clone();
                    cx.notify()
                });
            });
        if p.recommended {
            radio = radio.child(Badge::new(t(cx, "setup.recommended")))
        }
        if p.status == ProfileStatusDto::Experimental {
            radio =
                radio.child(Badge::new(t(cx, "setup.experimental")).variant(BadgeVariant::Outline))
        }
        let id = p.id.clone();
        let open = self.expanded.contains(&id);
        let estimate = tf(
            cx,
            "setup.estimatedPeak",
            &[
                (
                    "size",
                    TranslationValue::from(bytes(cx, Some(p.estimated_install_bytes))),
                ),
                (
                    "calibration",
                    TranslationValue::from(t(
                        cx,
                        if p.estimate_calibrated {
                            "setup.calibrated"
                        } else {
                            "setup.notCalibrated"
                        },
                    )),
                ),
            ],
        );
        let audio = p.torch.torchaudio.as_ref().map_or_else(
            || t(cx, "setup.noTorchaudio").to_string(),
            |a| format!("torchaudio {a}"),
        );
        let evidence = t(cx, "setup.compatibilityEvidence");
        let summary = gpui_kit::base::Button::new(SharedString::from(format!("evidence-{id}")))
            .accessibility_label(without_breaks(&evidence))
            .aria_expanded(open)
            .flex()
            .items_center()
            .gap(px(5.))
            .text_xs()
            .line_height(px(16.))
            .child(div().text_size(px(9.)).child(if open { "▼" } else { "▶" }))
            .child(evidence)
            .on_click(cx.listener(move |v, _, _, cx| {
                change(&mut v.expanded, &id, !open);
                cx.notify()
            }));
        let muted = cx.palette().muted_foreground;
        stack()
            .child(div().flex().items_center().min_h(px(19.25)).child(radio))
            .child(
                // The description hugs the label unless reasons follow it.
                column()
                    .when(reasons.is_empty(), |this| this.mt(px(-4.)))
                    .line_height(px(21.))
                    .text_color(muted)
                    .child(div().child(profile_summary(p)))
                    .child(div().child(audio))
                    .child(div().child(estimate)),
            )
            .when(disabled, |this| {
                this.child(
                    column().text_color(muted).children(
                        reasons
                            .into_iter()
                            .map(|reason| div().child(format!("•  {reason}"))),
                    ),
                )
            })
            .child(div().flex().child(summary))
            .when(open, |this| {
                this.child(
                    column()
                        .font_family(MONO_FONT)
                        .text_xs()
                        .line_height(px(16.))
                        .children(p.provenance.iter().map(|entry| div().child(entry.clone()))),
                )
            })
    }

    pub(super) fn profile_step(&self, s: &SetupStatusDto, cx: &Context<Self>) -> Vec<AnyElement> {
        let probe = &self.probe;
        let pending = probe.profiles.is_none() && probe.profiles_error.is_none();
        let mut out = Vec::new();
        if pending {
            out.push(
                skeleton("setup-profiles-loading")
                    .w_full()
                    .h(px(128.))
                    .into_any_element(),
            )
        }
        if let Some(e) = &probe.profiles_error {
            out.push(self.probe_notice("setup-profiles-error", e, cx))
        }
        let chosen = self.chosen(s, cx).map(|p| p.id.as_str());
        let offers = probe.profiles.as_deref().unwrap_or_default();
        let mut radios = RadioGroup::new("setup-profile");
        for p in offers {
            radios = radios.child(self.profile_field(p, s, chosen == Some(p.id.as_str()), cx))
        }
        out.push(
            column()
                .gap_6()
                .child(legend_block(
                    t(cx, "setup.setupProfile"),
                    Some(t(cx, "setup.profileHint")),
                    cx,
                ))
                .child(radios)
                .into_any_element(),
        );
        if !pending && offers.is_empty() {
            out.push(div().child(t(cx, "setup.noProfiles")).into_any_element())
        }
        out
    }

    fn accelerators(&self, p: Option<&ProfileDto>, cx: &Context<Self>) -> Div {
        let mut group = field_group();
        if let Some(p) = p {
            for a in &p.accelerators {
                let id = a.id.clone();
                group = group.child(
                    field()
                        .child(check_row(
                            format!("accelerator-{id}"),
                            a.name.clone().into(),
                            self.accelerators.contains(&id),
                            false,
                            Self::toggle(cx, move |v, yes| change(&mut v.accelerators, &id, yes)),
                        ))
                        .child(description(a.provenance.clone(), cx)),
                )
            }
            if p.accelerators.is_empty() {
                group = group.child(div().child(t(cx, "setup.noAccelerators")))
            }
        }
        column()
            .gap_6()
            .child(legend_block(
                t(cx, "setup.accelerators"),
                Some(t(cx, "setup.acceleratorsHint")),
                cx,
            ))
            .child(group)
    }

    fn curated(&self, cx: &Context<Self>) -> Div {
        let mut set = column().gap_6().child(legend_block(
            t(cx, "setup.curatedNodes"),
            Some(t(cx, "setup.curatedHint")),
            cx,
        ));
        if self.catalog.is_none() && self.catalog_error.is_none() {
            set = set.child(status_line(
                "setup-curated-loading",
                t(cx, "setup.loadingCurated"),
            ))
        }
        if let Some(e) = &self.catalog_error {
            let weak = cx.weak_entity();
            set = set.child(notice("setup-curated-error", e, cx).on_retry(move |_, cx| {
                let _ = weak.update(cx, |v, cx| {
                    v.load_catalog(cx);
                    cx.notify()
                });
            }))
        }
        let Some(nodes) = &self.catalog else {
            return set;
        };
        let mut group = field_group();
        for n in nodes {
            let id = n.id.clone();
            let mono = |text: SharedString| description(text, cx).font_family(MONO_FONT);
            let mut entry = field()
                .child(check_row(
                    format!("curated-{id}"),
                    n.name.clone().into(),
                    n.unavailable.is_none() && self.nodes.contains(&id),
                    n.unavailable.is_some(),
                    Self::toggle(cx, move |v, yes| change(&mut v.nodes, &id, yes)),
                ))
                .child(mono(tf(
                    cx,
                    "setup.curatedRepository",
                    &[("repository", TranslationValue::from(&n.repository))],
                )));
            if let Some(reason) = &n.unavailable {
                entry = entry.child(description(
                    tf(
                        cx,
                        "setup.curatedUnavailable",
                        &[("reason", TranslationValue::from(reason))],
                    ),
                    cx,
                ))
            }
            group = group.child(entry)
        }
        if nodes.is_empty() {
            group = group.child(div().child(t(cx, "setup.noCurated")))
        }
        set.child(group)
    }

    pub(super) fn options_step(
        &self,
        p: Option<&ProfileDto>,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let first = self.mode == Mode::FirstRun;
        let mut group = field_group();
        if first {
            group = group.child(
                field()
                    .child(field_label(t(cx, "setup.comfySource")))
                    .child(
                        ToggleGroup::new("comfy-source")
                            .variant(ToggleVariant::Outline)
                            .value(self.comfy)
                            .item("latest", t(cx, "setup.latestRelease"))
                            .item("master", t(cx, "setup.latestMaster"))
                            .item("tag", t(cx, "setup.specificTag"))
                            .on_change(cx.listener(|v, value: &SharedString, _, cx| {
                                v.comfy = match value.as_ref() {
                                    "master" => "master",
                                    "tag" => "tag",
                                    _ => "latest",
                                };
                                cx.notify()
                            })),
                    )
                    .child(description(
                        t(
                            cx,
                            if self.comfy == "master" {
                                "setup.masterHint"
                            } else {
                                "setup.tagHint"
                            },
                        ),
                        cx,
                    )),
            );
            if self.comfy == "tag" {
                let label = t(cx, "setup.comfyTag");
                group =
                    group.child(field().child(field_label(label.clone())).child(
                        TextInput::new(&self.tag).accessibility_label(without_breaks(&label)),
                    ))
            }
        } else {
            group = group.child(div().child(t(cx, "setup.keepCheckoutHint")))
        }
        let mut components = field_group();
        if self.mode == Mode::Repair {
            components = components.child(div().child(t(cx, "setup.repairComponents")))
        } else {
            components = components
                .child(check_row(
                    "manager",
                    t(cx, "setup.installManager"),
                    self.manager,
                    false,
                    Self::toggle(cx, |v, yes| v.manager = yes),
                ))
                .child(description(
                    t(
                        cx,
                        if first {
                            "setup.managerFirstRunHint"
                        } else {
                            "setup.managerConsentHint"
                        },
                    ),
                    cx,
                ))
                .child(self.accelerators(p, cx))
        }
        components = components.child(check_row(
            "clean-cache",
            t(cx, "setup.cleanCacheAfter"),
            self.clean,
            false,
            Self::toggle(cx, |v, yes| v.clean = yes),
        ));
        group = group.child(
            column()
                .gap_3()
                .child(legend_block(t(cx, "setup.optionalComponents"), None, cx))
                .child(components),
        );
        if first {
            group = group.child(self.curated(cx))
        }
        vec![group.into_any_element()]
    }

    pub(super) fn review_step(
        &self,
        s: &SetupStatusDto,
        p: Option<&ProfileDto>,
        ready: bool,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let first = self.mode == Mode::FirstRun;
        let manager = t(
            cx,
            if self.mode == Mode::Repair {
                "setup.recordedComponents"
            } else if !self.manager {
                "setup.managerOff"
            } else if first {
                "setup.managerSelected"
            } else {
                "setup.managerSelectedConsent"
            },
        );
        let cache = t(
            cx,
            if self.clean {
                "setup.cleanCache"
            } else {
                "setup.keepCache"
            },
        );
        let python = if self.source == Kind::Managed {
            tf(
                cx,
                "setup.managedVersion",
                &[(
                    "version",
                    TranslationValue::from(p.map_or("", |p| p.python.as_str())),
                )],
            )
        } else {
            self.path.read(cx).value()
        };
        let checkout = if !first {
            t(cx, "setup.keepCheckout")
        } else {
            match self.comfy {
                "tag" => self.tag.read(cx).value(),
                "master" => t(cx, "setup.latestOnMaster"),
                _ => t(cx, "setup.latestPublished"),
            }
        };
        let names = |items: Vec<&str>| {
            if items.is_empty() {
                t(cx, "common.noneSelected")
            } else {
                items.join(", ").into()
            }
        };
        let accelerators = if self.mode == Mode::Repair {
            t(cx, "setup.recordedChoices")
        } else {
            names(
                p.into_iter()
                    .flat_map(|p| &p.accelerators)
                    .filter(|a| self.accelerators.contains(&a.id))
                    .map(|a| a.name.as_str())
                    .collect(),
            )
        };
        let nodes = self
            .catalog
            .iter()
            .flatten()
            .filter(|n| self.nodes.contains(&n.id))
            .collect::<Vec<_>>();
        let mut terms = vec![
            term(
                t(cx, "setup.installRoot"),
                mono_text(s.install_root.clone()),
                cx,
            ),
            term(
                t(cx, "setup.mode"),
                value_text(t(cx, mode_title(self.mode))),
                cx,
            ),
            term("Python".into(), mono_text(python), cx),
            term(
                t(cx, "setup.profile"),
                value_text(p.map_or_else(
                    || t(cx, "setup.noEligibleProfile"),
                    |p| p.label.clone().into(),
                )),
                cx,
            ),
            term(t(cx, "nav.comfyui"), value_text(checkout), cx),
            term(
                t(cx, "setup.managerCache"),
                value_text(format!("{manager} / {cache}")),
                cx,
            ),
            term(t(cx, "setup.accelerators"), value_text(accelerators), cx),
        ];
        if first {
            terms.push(term(
                t(cx, "setup.curatedNodes"),
                value_text(names(nodes.iter().map(|n| n.name.as_str()).collect())),
                cx,
            ))
        }
        let mut out = vec![
            term_grid(terms).into_any_element(),
            div().child(t(cx, "setup.reviewHint")).into_any_element(),
        ];
        if self.third_party_consent() {
            let mut sources = Vec::new();
            if self.manager {
                sources.push(MANAGER_SOURCE.to_string())
            }
            sources.extend(nodes.iter().map(|n| n.repository.clone()));
            let list = column()
                .id("third-party-sources")
                .role(Role::List)
                .aria_label(without_breaks(&t(cx, "setup.thirdPartySources")))
                .mt_2()
                .font_family(MONO_FONT)
                .text_xs()
                .line_height(px(16.))
                .children(sources.into_iter().map(|source| {
                    div()
                        .id(SharedString::from(format!("source-{source}")))
                        .role(Role::ListItem)
                        .aria_label(source.clone())
                        .test_support()
                        .child(source)
                }));
            out.push(
                Alert::new()
                    .icon(Lucide::Info)
                    .title(t(cx, "setup.thirdParty"))
                    .child(
                        column()
                            .text_color(cx.palette().muted_foreground)
                            .child(div().child(t(cx, "setup.thirdPartyDisclosure")))
                            .child(list),
                    )
                    .into_any_element(),
            )
        }
        if !ready {
            out.push(
                Alert::destructive()
                    .title(t(cx, "setup.notReady"))
                    .description(t(cx, "setup.notReadyHint"))
                    .into_any_element(),
            )
        }
        if let Some(e) = &self.run.read(cx).error {
            out.push(notice("setup-start-error", e, cx).into_any_element())
        }
        out
    }
}

/// The first line of a profile's description.
pub(super) fn profile_summary(p: &ProfileDto) -> String {
    let cuda = if p.torch.cuda == "cpu" {
        "CPU".to_owned()
    } else {
        format!("CUDA {}", p.torch.cuda)
    };
    format!(
        "Python {} · torch {} · {cuda} · {}",
        p.python, p.torch.torch, p.triton
    )
}
