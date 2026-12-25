//! `updates-panel.tsx`: signed updates of the app itself.
use super::*;

#[derive(Default)]
pub(super) struct Updates {
    pub(super) status: Option<UpdateStatusDto>,
    pub(super) offer: Option<UpdateOfferDto>,
    pub(super) checked: bool,
    pub(super) checking: bool,
    pub(super) installing: bool,
    progress: Option<UpdateProgressDto>,
    pub(super) install_error: Option<IpcError>,
}
fn mib(bytes: f64) -> String {
    format!("{:.1}", bytes / 1048576.)
}
/// The share of a download with a known size, at most 100.
fn percent(progress: &UpdateProgressDto) -> Option<f32> {
    match progress {
        UpdateProgressDto::Downloading {
            downloaded_bytes,
            total_bytes: Some(total),
        } if *total > 0. => Some((downloaded_bytes / total * 100.).min(100.) as f32),
        _ => None,
    }
}
fn describe(progress: &UpdateProgressDto, cx: &App) -> SharedString {
    match progress {
        UpdateProgressDto::Downloading {
            downloaded_bytes,
            total_bytes,
        } => match total_bytes.filter(|n| *n > 0.) {
            Some(total) => tf(
                cx,
                "settings.updates.downloadingTotal",
                &[
                    ("downloaded", mib(*downloaded_bytes).into()),
                    ("total", mib(total).into()),
                ],
            ),
            None => tf(
                cx,
                "settings.updates.downloading",
                &[("downloaded", mib(*downloaded_bytes).into())],
            ),
        },
        UpdateProgressDto::Installing => t(cx, "settings.updates.installing"),
        UpdateProgressDto::Restarting => t(cx, "settings.updates.restarting"),
        UpdateProgressDto::Failed { .. } => t(cx, "settings.updates.failed"),
    }
}
impl SettingsPage {
    pub(super) fn load_update_status(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let task = Backend::call(cx, |s| async move { app::app_update_status(&s).await });
        self.watch(task, w, cx, |s, result, _, _| {
            if let Ok(status) = result {
                s.updates.status = Some(status)
            }
        });
    }
    fn check_updates(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let u = &mut self.updates;
        if u.checking || u.installing {
            return;
        }
        u.checking = true;
        u.progress = None;
        u.offer = None;
        u.checked = false;
        let task = Backend::call(cx, |s| async move { app::app_update_check(&s).await });
        self.watch(task, w, cx, |s, r, w, cx| {
            s.updates.checking = false;
            match r {
                Ok(offer) => {
                    s.updates.checked = true;
                    s.updates.offer = offer
                }
                Err(e) => Self::toast_error(&e, w, cx),
            }
        });
    }
    fn install(&mut self, cx: &mut Context<Self>) {
        if self.maintenance_busy(cx) || self.updates.installing {
            return;
        }
        // The id echoed back is the one of the offer the user reviewed.
        let Some(id) = self.updates.offer.as_ref().map(|o| o.update_id.clone()) else {
            return;
        };
        self.updates.installing = true;
        self.updates.install_error = None;
        let (sink, mut events) = channel_sink();
        let command = Backend::call(cx, move |s| async move {
            app::app_update_install(&s, id, sink).await
        });
        cx.spawn(async move |this, cx| {
            while let Some(progress) = events.recv().await {
                if this
                    .update(cx, |s, cx| {
                        s.updates.progress = Some(progress);
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
            let result = command.await;
            let _ = this.update(cx, |s, cx| {
                s.updates.installing = false;
                if let Err(e) = result {
                    s.install_failed(e)
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    /// The installer consumed the reviewed offer; a new check starts a new review.
    pub(super) fn install_failed(&mut self, error: IpcError) {
        let u = &mut self.updates;
        u.installing = false;
        u.checked = false;
        u.offer = None;
        u.progress = None;
        u.install_error = Some(error)
    }
    fn offer(&self, offer: &UpdateOfferDto, cx: &Context<Self>) -> Div {
        let u = &self.updates;
        let mut heading = column(4.).child(div().font_weight(FontWeight::SEMIBOLD).child(tf(
            cx,
            "settings.updates.available",
            &[("version", (&offer.version).into())],
        )));
        if let Some(date) = &offer.date {
            heading = heading.child(hint(
                tf(cx, "settings.updates.released", &[("date", date.into())]),
                cx,
            ))
        }
        let mut body = column(12.).child(heading);
        if let Some(notes) = &offer.notes {
            body = body.child(
                div()
                    .id("release-notes")
                    .max_h(px(240.))
                    .rounded(crate::shared::theme::RADIUS_MD)
                    .bg(cx.palette().muted)
                    .p_3()
                    .text_xs()
                    .line_height(px(16.))
                    .child(notes.clone())
                    .scroll_y(),
            )
        }
        body = body.child(hint(t(cx, "settings.updates.installHint"), cx));
        if let Some(p) = &u.progress {
            body = body.child(
                column(8.)
                    .child(describe(p, cx))
                    .children(percent(p).map(|value| Progress::new("update-progress", value))),
            )
        }
        body.child(
            row().child(
                Button::new("install")
                    .icon(Lucide::Download)
                    .label(t(cx, "settings.updates.installRestart"))
                    .disabled(u.installing || self.maintenance_busy(cx))
                    .on_click(cx.listener(|s, _, _, cx| s.install(cx))),
            ),
        )
    }
    pub(super) fn update_card(&self, cx: &Context<Self>) -> Card {
        let u = &self.updates;
        let card = Card::new()
            .title(t(cx, "settings.updates.title"))
            .description(
                u.status
                    .as_ref()
                    .map(|s| {
                        tf(
                            cx,
                            "settings.updates.installed",
                            &[("version", (&s.current_version).into())],
                        )
                    })
                    .unwrap_or_else(|| t(cx, "settings.updates.signedHint")),
            );
        let Some(status) = &u.status else { return card };
        if !status.configured {
            return card.child(muted(t(cx, "settings.updates.unconfigured"), cx));
        }
        let mut body = column(16.).child(
            row().child(
                Button::new("check-update")
                    .outline()
                    .icon(Lucide::RefreshCw)
                    .disabled(u.checking || u.installing)
                    .label(t(cx, "settings.updates.check"))
                    .on_click(cx.listener(|s, _, w, cx| s.check_updates(w, cx))),
            ),
        );
        if let Some(offer) = &u.offer {
            body = body.child(self.offer(offer, cx))
        } else if u.checked {
            body = body.child(muted(t(cx, "settings.updates.upToDate"), cx))
        }
        if let Some(e) = &u.install_error {
            body = body.child(
                Alert::destructive()
                    .title(t(cx, "settings.updates.notInstalled"))
                    .description(error_message(cx, e)),
            )
        }
        card.child(body)
    }
}
#[test]
fn download_progress_is_capped_and_needs_a_total() {
    let at = |downloaded_bytes, total_bytes| {
        percent(&UpdateProgressDto::Downloading {
            downloaded_bytes,
            total_bytes,
        })
    };
    assert_eq!(at(5., Some(10.)), Some(50.));
    assert_eq!(at(12., Some(10.)), Some(100.));
    assert_eq!(at(5., None), None);
    assert_eq!(at(5., Some(0.)), None);
}
