//! The lines of the box, from the top. No name of a screen or of a window is among them: the name
//! is given by whoever asked.

use rust_i18n::t;
use sysdeck_overlay::Role;

use crate::asking::Choice;
use crate::cli::Asked;

pub fn words(asked: Asked, chosen: Choice) -> Vec<(String, Role)> {
    let what = match asked {
        Asked::Screen => t!("confirm.screen"),
        Asked::Window => t!("confirm.window"),
        Asked::Area => t!("confirm.area"),
    };
    let mut lines = vec![
        (t!("confirm.title").into_owned(), Role::Title),
        (what.into_owned(), Role::What),
        (t!("confirm.hint").into_owned(), Role::Quiet),
        (String::new(), Role::Gap),
    ];
    let answers = [
        (Choice::No, t!("confirm.no")),
        (Choice::Yes, t!("confirm.yes")),
    ];
    for (choice, text) in answers {
        let mark = if choice == chosen { '>' } else { ' ' };
        lines.push((format!("{mark} {text}"), Role::Typed));
    }
    lines.push((String::new(), Role::Gap));
    lines.push((t!("confirm.help").into_owned(), Role::Quiet));
    lines
}
