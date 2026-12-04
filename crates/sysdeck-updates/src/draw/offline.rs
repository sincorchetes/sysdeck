//! What is said of the updates for the next start, and the question before taking it back.

use ratatui::{Frame, layout::Rect, style::Style, text::Line};
use rust_i18n::t;
use sysdeck_packagekit::UPGRADE_COMMAND;
use sysdeck_packagekit_view::{Question, draw_confirm};
use sysdeck_panel::palette;

use crate::panel::UpdatesPanel;

/// What waits for the next start, or how the last one went; nothing when there is neither.
pub(super) fn banner(panel: &UpdatesPanel) -> Option<Line<'static>> {
    let offline = &panel.offline;
    let said = |text: String, color| Some(Line::styled(text, Style::new().fg(color)));
    if offline.scheduled {
        let text = t!("scheduled", count = offline.prepared);
        return said(text.into_owned(), palette::warn());
    }
    let last = offline.last.as_ref()?;
    if last.success {
        let text = t!("last_offline", count = last.packages);
        said(text.into_owned(), palette::muted())
    } else {
        let text = t!("last_offline_failed", error = last.error);
        said(text.into_owned(), palette::bad())
    }
}

pub(super) fn draw_unschedule(frame: &mut Frame, area: Rect) {
    let question = Question {
        title: t!("unschedule_title").into_owned(),
        question: t!("unschedule_question").into_owned(),
        details: vec![],
        warning: None,
        hint: t!("unschedule_hint").into_owned(),
    };
    draw_confirm(frame, area, &question, None);
}

/// The question before writing the command of an upgrade PackageKit cannot make.
pub(super) fn draw_by_hand(frame: &mut Frame, area: Rect) {
    let question = Question {
        title: t!("by_hand_title").into_owned(),
        question: t!("by_hand_question").into_owned(),
        details: vec![UPGRADE_COMMAND.to_owned()],
        warning: None,
        hint: t!("by_hand_hint").into_owned(),
    };
    draw_confirm(frame, area, &question, None);
}
