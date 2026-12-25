//! The custom nodes review, handed to setup so that neither feature reaches into the other.

use std::rc::Rc;

use crate::{
    features::{
        custom_nodes::{ReviewDialogProps, review_dialog},
        setup::{CuratedReviewProps, RenderCuratedReview},
    },
    shared::i18n::t,
};

pub fn curated_review() -> RenderCuratedReview {
    Rc::new(|props: CuratedReviewProps, window, cx| {
        let review = ReviewDialogProps {
            title: t(cx, "app.reviewCuratedNodes"),
            commit_label: t(cx, "app.approveRetry"),
            close_label: t(cx, "app.backToSetup"),
            allow_remember_source: false,
            plans: props.plans,
            busy: props.busy,
            on_commit: props.on_commit,
            on_close: props.on_close,
            on_cancel: props.on_cancel,
            notice: props.notice,
        };
        review_dialog(review, window, cx)
    })
}
