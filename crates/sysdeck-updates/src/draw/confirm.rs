//! The question before updating, with the restart the updates ask for.

use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_packagekit::Restart;
use sysdeck_packagekit_view::{Question, draw_confirm as draw_question};

use super::describe_restart;
use crate::panel::Confirm;

pub(super) fn draw_confirm(frame: &mut Frame, area: Rect, confirm: &Confirm) {
    let question = Question {
        title: t!("confirm_title").into_owned(),
        question: t!("confirm_question", count = confirm.ids.len()).into_owned(),
        details: vec![],
        warning: (confirm.restart != Restart::None).then(|| describe_restart(confirm.restart)),
        hint: t!("confirm_hint").into_owned(),
    };
    draw_question(frame, area, &question, Some(&confirm.plan));
}
