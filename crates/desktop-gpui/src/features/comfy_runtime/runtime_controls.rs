//! `runtime-controls.tsx`: the live status chip and the Start/Stop button of the top bar.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Window, div};
use presentation::ipc::comfy_dto::{LifecycleDto, StartResultDto};

use super::lifecycle_badge;
use crate::shared::{
    i18n::{t, tf},
    stores::RuntimeStore,
    ui::{Button, Lucide, error_message, toast},
};

pub struct RuntimeControls {
    runtime: Entity<RuntimeStore>,
}

impl RuntimeControls {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            runtime: RuntimeStore::acquire(cx),
        }
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let started = self.runtime.update(cx, |store, cx| store.start(cx));
        window
            .spawn(cx, async move |cx| {
                let result = started.await;
                cx.update(|window, cx| match result {
                    Ok(StartResultDto::PortConflict { requested, .. }) => toast::error(
                        window,
                        cx,
                        tf(
                            cx,
                            "runtime.controls.portConflict",
                            &[("port", requested.into())],
                        ),
                    ),
                    Ok(StartResultDto::Started { .. }) => {}
                    Err(error) => toast::error(window, cx, error_message(cx, &error)),
                })
            })
            .detach_and_log_err(cx);
    }

    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stopped = self.runtime.update(cx, |store, cx| store.stop(cx));
        window
            .spawn(cx, async move |cx| {
                let result = stopped.await;
                cx.update(|window, cx| {
                    if let Err(error) = result {
                        toast::error(window, cx, error_message(cx, &error));
                    }
                })
            })
            .detach_and_log_err(cx);
    }
}

impl Render for RuntimeControls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let runtime = self.runtime.read(cx);
        let lifecycle = runtime.status().map(|status| status.lifecycle);
        let pending = runtime.pending();
        let button = if matches!(
            lifecycle,
            Some(LifecycleDto::Starting | LifecycleDto::Running)
        ) {
            Button::new("runtime-stop")
                .outline()
                .icon(Lucide::Square)
                .label(t(cx, "common.stop"))
                .disabled(pending.stop)
                .on_click(cx.listener(|this, _, window, cx| this.stop(window, cx)))
        } else {
            Button::new("runtime-start")
                .icon(Lucide::Play)
                .label(t(cx, "common.start"))
                .loading(pending.start)
                .disabled(
                    pending.start
                        || lifecycle.is_none()
                        || lifecycle == Some(LifecycleDto::Stopping),
                )
                .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)))
        };
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(lifecycle_badge(cx, lifecycle))
            .child(button)
    }
}
