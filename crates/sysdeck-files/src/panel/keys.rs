//! The keys of the panel.

use std::path::PathBuf;

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome, Shortcut, ShortcutGroup};

use super::{FilesPanel, Typing};
use crate::model::start_folder;

/// How many entries a page is.
const PAGE: isize = 10;

pub(super) fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![
        ShortcutGroup::new(
            t!("keys_files"),
            vec![
                Shortcut::new("j/k", t!("key_select")),
                Shortcut::new("PgUp/PgDn", t!("key_page")),
                Shortcut::new("Home/End", t!("key_ends")),
                Shortcut::new("Enter/l/\u{2192}", t!("key_enter")),
                Shortcut::new("Backspace/-", t!("key_up")),
                Shortcut::new("g", t!("key_goto")),
                Shortcut::new("~", t!("key_home")),
                Shortcut::new("/", t!("key_filter")),
                Shortcut::new("f", t!("key_clear")),
                Shortcut::new(".", t!("key_hidden")),
                Shortcut::new("s", t!("key_sort")),
                Shortcut::new("r", t!("key_reload")),
                Shortcut::new("Click", t!("key_click")),
                Shortcut::new("2\u{d7}Click", t!("key_double_click")),
                Shortcut::new("Wheel", t!("key_wheel")),
            ],
        ),
        ShortcutGroup::new(
            t!("keys_operations"),
            vec![
                Shortcut::new("Space", t!("key_mark")),
                Shortcut::new("*", t!("key_mark_all")),
                Shortcut::new("u", t!("key_unmark")),
                Shortcut::new("y", t!("key_copy")),
                Shortcut::new("x", t!("key_cut")),
                Shortcut::new("p", t!("key_paste")),
                Shortcut::new("a", t!("key_new")),
                Shortcut::new("R", t!("key_rename")),
                Shortcut::new("d", t!("key_trash")),
                Shortcut::new("D", t!("key_delete")),
                Shortcut::new("T", t!("key_trash_open")),
                Shortcut::new("U", t!("key_restore")),
                Shortcut::new("E", t!("key_empty")),
                Shortcut::new("i", t!("key_install")),
                Shortcut::new("o/O", t!("key_open")),
            ],
        ),
    ]
}

impl FilesPanel {
    pub(super) fn press(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.jump(false),
            KeyCode::End => self.jump(true),
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => self.down(),
            KeyCode::Backspace | KeyCode::Char('-') => self.up(),
            KeyCode::Char('g') => self.ask(Typing::Path),
            KeyCode::Char('/') => self.ask(Typing::Filter),
            KeyCode::Char('~') => self.enter(start_folder()),
            KeyCode::Char('f') => self.filter_by(String::new()),
            KeyCode::Char('.') => self.toggle_hidden(),
            KeyCode::Char('s') => {
                self.sort = self.sort.next();
                self.resort();
                self.preview_current();
            }
            KeyCode::Char('r') => self.reload(),
            code => self.operate(code),
        }
    }

    /// The keys that act on files.
    fn operate(&mut self, code: KeyCode) {
        let makes_changes_here = matches!(code, KeyCode::Char('x' | 'p' | 'a' | 'R' | 'd'));
        if makes_changes_here && self.refuse_in_trash() {
            return;
        }
        match code {
            KeyCode::Char(' ') => self.toggle_mark(),
            KeyCode::Char('*') => self.mark_all(),
            KeyCode::Char('u') => self.clear_marks(),
            KeyCode::Char('T') => self.open_trash(),
            KeyCode::Char('i') => self.ask_install(),
            KeyCode::Char('o') => self.open_current(false),
            KeyCode::Char('O') => self.open_current(true),
            KeyCode::Char('S') => self.ask_send(),
            KeyCode::Char('U') => self.restore(),
            KeyCode::Char('E') => self.ask_empty(),
            KeyCode::Char('y') => self.yank(false),
            KeyCode::Char('x') => self.yank(true),
            KeyCode::Char('p') => self.paste(),
            KeyCode::Char('a') => self.ask_new(),
            KeyCode::Char('R') => self.ask_rename(),
            KeyCode::Char('d') => self.ask_trash(),
            KeyCode::Char('D') => self.ask_delete(),
            _ => {}
        }
    }

    /// Opens the box where a path or a filter is typed.
    fn ask(&mut self, what: Typing) {
        let (title, question) = match what {
            Typing::Filter => (t!("filter_title"), t!("filter_question")),
            _ => (t!("goto_title"), t!("goto_question")),
        };
        self.typing = Some((what, LineForm::new(title, question)));
    }

    /// A key while a line is being typed.
    pub(super) fn type_in(&mut self, code: KeyCode) {
        let Some((what, form)) = self.typing.as_mut() else {
            return;
        };
        let what = *what;
        let outcome = form.handle_key(code);
        if matches!(outcome, LineOutcome::Cancelled) {
            self.typing = None;
            self.drop_waiting();
        }
        if let Some(text) = typed(outcome) {
            self.typing = None;
            match what {
                Typing::Filter => self.filter_by(text),
                Typing::Path => self.go_to(&text),
                Typing::Create => self.created(&text),
                Typing::Rename => self.renamed(&text),
                Typing::Delete => self.deleted(&text),
            }
        }
    }

    /// Shows only the entries with `text` in their name (nothing typed shows them all).
    pub(super) fn filter_by(&mut self, text: String) {
        self.filter = text;
        let names: Vec<String> = self.visible().iter().map(|e| e.name.clone()).collect();
        let on = self.selected.clone().filter(|n| names.contains(n));
        match on.or_else(|| names.first().cloned()) {
            Some(name) => self.select(name),
            None => self.preview_current(),
        }
    }

    fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.filter_by(self.filter.clone());
    }

    /// Goes to a path the user typed: `~` is the home folder, and one that is not absolute
    /// is from the folder this is.
    fn go_to(&mut self, typed: &str) {
        let path = if let Some(rest) = typed.strip_prefix('~') {
            start_folder().join(rest.trim_start_matches('/'))
        } else {
            let path = PathBuf::from(typed);
            if path.is_absolute() {
                path
            } else {
                self.folder.join(path)
            }
        };
        self.enter(lexical(&path));
    }
}

/// What the line being typed asked for.
fn typed(outcome: LineOutcome) -> Option<String> {
    match outcome {
        LineOutcome::Submit(text) => Some(text),
        LineOutcome::Open | LineOutcome::Cancelled => None,
    }
}

/// A path with its `.` and `..` worked out as words, without asking the disk: `/a/b/../c` is
/// `/a/c`, and going up from the root stays at the root.
pub(super) fn lexical(path: &std::path::Path) -> PathBuf {
    use std::path::Component;
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                if clean.parent().is_some() {
                    clean.pop();
                }
            }
            Component::CurDir => {}
            other => clean.push(other),
        }
    }
    if clean.as_os_str().is_empty() {
        PathBuf::from("/")
    } else {
        clean
    }
}
