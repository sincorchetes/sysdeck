//! The question before updating, with the restart the updates ask for.

use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_packagekit::Restart;
use sysdeck_packagekit_view::{Question, draw_confirm as draw_question};

use super::describe_restart;
use crate::panel::Confirm;

pub(super) fn draw_confirm(frame: &mut Frame, area: Rect, confirm: &Confirm, whole: bool) {
    let question = Question {
        title: if confirm.offline {
            t!("offline_title")
        } else {
            t!("confirm_title")
        }
        .into_owned(),
        question: match (confirm.offline, whole) {
            (true, true) => t!("offline_whole_question", count = confirm.ids.len()),
            (true, false) => t!("offline_question", count = confirm.ids.len()),
            (false, true) => t!("whole_question", count = confirm.ids.len()),
            (false, false) => t!("confirm_question", count = confirm.ids.len()),
        }
        .into_owned(),
        details: vec![],
        warning: match confirm.restart {
            Restart::None if confirm.restart_unknown => Some(t!("restart_unknown").into_owned()),
            Restart::None => None,
            restart => Some(describe_restart(restart)),
        },
        hint: if confirm.offline {
            t!("offline_hint")
        } else {
            t!("confirm_hint")
        }
        .into_owned(),
    };
    draw_question(frame, area, &question, Some(&confirm.plan));
}
