//! The box that asks for a yes before something is sent to the trash.

use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::ask_box_titled;

use super::sanitize;
use crate::panel::Confirm;

const WIDTH: u16 = 64;

pub(crate) fn confirm(confirm: &Confirm, frame: &mut Frame, area: Rect) {
    let question = [sanitize(&confirm.question)];
    ask_box_titled(frame, area, WIDTH, &t!("trash_title"), &question);
}
