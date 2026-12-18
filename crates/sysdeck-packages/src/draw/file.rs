//! The path of a package file being typed, and the question before one that nothing signs.

use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_packagekit_view::{Question, draw_confirm};

use crate::{
    file::Problem,
    panel::{PackagesPanel, Stage},
};

fn said(problem: Problem) -> String {
    match problem {
        Problem::Path => t!("file_bad_path"),
        Problem::Kind => t!("file_bad_kind"),
        Problem::Missing => t!("file_missing"),
        Problem::Unsafe => t!("file_unsafe"),
        Problem::Changed => t!("file_changed"),
    }
    .into_owned()
}

pub(super) fn draw(panel: &PackagesPanel, frame: &mut Frame, area: Rect) {
    let question = if let Some(typing) = &panel.file_box {
        Question {
            title: t!("file_title").into_owned(),
            question: t!("file_ask").into_owned(),
            details: vec![format!("{}\u{2588}", typing.typed)],
            warning: typing.problem.map(said),
            hint: t!("file_hint").into_owned(),
        }
    } else if let Stage::Untrusted(file, typed) = &panel.stage {
        Question {
            title: t!("untrusted_title").into_owned(),
            question: t!("untrusted_question", name = file.name).into_owned(),
            details: vec![file.path.clone(), format!("> {typed}\u{2588}")],
            warning: Some(t!("untrusted_warning").into_owned()),
            hint: t!("untrusted_hint").into_owned(),
        }
    } else {
        return;
    };
    draw_confirm(frame, area, &question, None);
}
