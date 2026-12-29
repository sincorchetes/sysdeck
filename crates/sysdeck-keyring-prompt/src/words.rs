//! The lines of the box, from the top: the same words as the rest of sysdeck.

use rust_i18n::t;
use sysdeck_core::keyring::prompt::{Action, Kind, Verdict};
use sysdeck_overlay::Role;

use crate::ask::{Active, Stage, Wants};

const MASK: char = '•';
const CURSOR: char = '▏';
/// The most of what is typed that is drawn: how long a long password is stays untold.
const MARKS: usize = 32;

/// The box that asks whether a program may have the secrets: who, what it wants, the three
/// answers (the chosen one marked) and the keys.
fn allow_words(active: &Active, wants: &Wants) -> Vec<(String, Role)> {
    let wanted = match wants.action {
        Action::Read => t!("wants_read"),
        Action::Write => t!("wants_write"),
    };
    let mut lines = vec![
        (t!("title_allow").into_owned(), Role::Title),
        (wants.program.clone(), Role::What),
        (wanted.into_owned(), Role::Quiet),
        (String::new(), Role::Gap),
    ];
    let options = [
        (Verdict::Once, t!("choice_once")),
        (Verdict::Always, t!("choice_always")),
        (Verdict::Never, t!("choice_never")),
    ];
    for (verdict, text) in options {
        let mark = if active.chosen == Some(verdict) {
            '>'
        } else {
            ' '
        };
        lines.push((format!("{mark} {text}"), Role::Typed));
    }
    lines.push((String::new(), Role::Gap));
    lines.push((t!("help_allow").into_owned(), Role::Quiet));
    lines
}

pub(crate) fn words(active: &Active) -> Vec<(String, Role)> {
    if let Some(wants) = &active.wants {
        return allow_words(active, wants);
    }
    let creating = active.kind == Kind::Create;
    let (title, what, help) = match active.kind {
        Kind::Create => (t!("title_create"), t!("what_create"), t!("help_create")),
        Kind::Login => (t!("title_login"), t!("what_login"), t!("help_login")),
        Kind::Unlock | Kind::Allow => (t!("title_unlock"), t!("what_unlock"), t!("help_unlock")),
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
