//! The lines of the box, from the top: the same words as the rest of sysdeck.

use rust_i18n::t;
use sysdeck_core::keyring::prompt::Kind;
use sysdeck_overlay::Role;

use crate::ask::{Active, Stage};

const MASK: char = '•';
const CURSOR: char = '▏';
/// The most of what is typed that is drawn: how long a long password is stays untold.
const MARKS: usize = 32;

pub(crate) fn words(active: &Active) -> Vec<(String, Role)> {
    let creating = active.kind == Kind::Create;
    let (title, what, help) = if creating {
        (t!("title_create"), t!("what_create"), t!("help_create"))
    } else {
        (t!("title_unlock"), t!("what_unlock"), t!("help_unlock"))
    };
    let mut lines = vec![
        (title.into_owned(), Role::Title),
        (what.into_owned(), Role::What),
        (String::new(), Role::Gap),
    ];
    if active.login_changed && active.kind == Kind::Unlock {
        lines.push((t!("login_changed").into_owned(), Role::Quiet));
    }
    if let Some(left) = active.attempts_left {
        lines.push((t!("wrong", count = left).into_owned(), Role::Wrong));
    }
    if active.mismatch {
        lines.push((t!("mismatch").into_owned(), Role::Wrong));
    }
    let label = match active.stage {
        Stage::First => t!("password"),
        Stage::Again => t!("again"),
    };
    let typed = MASK
        .to_string()
        .repeat(active.typed.chars().count().min(MARKS));
    lines.push((format!("{label}{typed}{CURSOR}"), Role::Typed));
    if creating && active.stage == Stage::First {
        lines.push((sysdeck_strength::describe(&active.typed, &[]), Role::Quiet));
    }
    if creating {
        lines.push((t!("no_recovery").into_owned(), Role::Quiet));
    }
    lines.push((String::new(), Role::Gap));
    lines.push((help.into_owned(), Role::Quiet));
    lines
}

#[cfg(test)]
mod tests;
