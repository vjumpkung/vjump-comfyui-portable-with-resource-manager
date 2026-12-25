//! `choice-dialog.tsx`: a question with a few explicit outcomes.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div, px};
use presentation::ipc::download_dto::{ConflictChoiceDto, FileIdentityDto};

use super::{dialog_body, dialog_footer};
use crate::shared::{theme::PaletteExt as _, ui::*};

pub(super) struct Choice {
    pub id: &'static str,
    pub label: SharedString,
    pub variant: ButtonVariant,
    pub disabled: bool,
}

/// Keeping both needs nothing; overwriting needs the identity of the file seen.
pub(super) fn choice_target(
    overwrite: bool,
    current: &Option<FileIdentityDto>,
) -> Option<ConflictChoiceDto> {
    if overwrite {
        Some(ConflictChoiceDto::Overwrite {
            approved: Some(current.clone()?),
        })
    } else {
        Some(ConflictChoiceDto::KeepBoth)
    }
}

pub(super) fn choice_body<V: 'static>(
    description: SharedString,
    note: Option<SharedString>,
    choices: Vec<Choice>,
    busy: bool,
    on_choose: fn(&mut V, &'static str, &mut Window, &mut Context<V>),
    cx: &mut Context<V>,
) -> Div {
    let muted = cx.palette().muted_foreground;
    let mut footer = dialog_footer();
    for choice in choices {
        let id = choice.id;
        footer = footer.child(
            Button::new(id)
                .variant(choice.variant)
                .label(choice.label)
                .disabled(busy || choice.disabled)
                .on_click(cx.listener(move |view, _, window, cx| on_choose(view, id, window, cx))),
        );
    }
    dialog_body(cx, description)
        .children(note.map(|note| {
            div()
                .text_xs()
                .line_height(px(16.))
                .text_color(muted)
                .child(note)
        }))
        .child(footer)
}
