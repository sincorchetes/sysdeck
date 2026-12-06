//! Opening the file under the cursor with the program the user has for it.
//!
//! In a graphical session the portal does it (see [`crate::send`]). Without one, only text can
//! be opened: the editor of the user is written in a new tab of the Terminal panel, for them to
//! start, and anything else is told as not openable. sysdeck never runs the editor itself.

use std::path::{Path, PathBuf};

use rust_i18n::t;

use super::FilesPanel;
use crate::{
    job::Command,
    model::{Kind, Preview},
    send::Trouble,
};

/// What is being opened, until the portal answers.
struct Pending {
    path: PathBuf,
    /// Whether the preview said it is text, which is what a terminal can open.
    text: bool,
}

/// State of the opening of a file.
pub(crate) struct Opening {
    pending: Option<Pending>,
    /// The command to write in a terminal, until the shell takes it.
    pub(super) command: Option<String>,
    /// `$VISUAL`, or else `$EDITOR`: the program the terminal opens text with.
    pub(crate) editor: Option<String>,
}

impl Default for Opening {
    fn default() -> Self {
        let from_env = |name| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        Self {
            pending: None,
            command: None,
            editor: from_env("VISUAL").or_else(|| from_env("EDITOR")),
        }
    }
}

impl FilesPanel {
    /// Opens the file under the cursor; with `choose` the portal asks which program first.
    pub(super) fn open_current(&mut self, choose: bool) {
        if self.opening.pending.is_some() {
            self.notice = Some(t!("busy").into_owned());
            return;
        }
        let Some(entry) = self.current().filter(|e| e.kind == Kind::File && e.exact) else {
            self.notice = Some(t!("open_only_files").into_owned());
            return;
        };
        let path = self.folder.join(&entry.name);
        let text = matches!(self.preview, Preview::Text { .. });
        self.opening.pending = Some(Pending {
            path: path.clone(),
            text,
        });
        if !self.send(Command::Open { path, choose }) {
            self.opening.pending = None;
        }
    }

    /// The portal answered: the line below says how it went, and a text file that no program
    /// could be started for goes to the terminal.
    pub(super) fn opened(&mut self, result: Result<(), Trouble>) {
        let Some(pending) = self.opening.pending.take() else {
            return;
        };
        let no_desktop = matches!(result, Err(Trouble::NoPortal | Trouble::NoApplication));
        match result {
            Ok(()) => self.work.info = Some(t!("open_done").into_owned()),
            Err(_) if no_desktop => self.open_in_terminal(&pending),
            Err(trouble) => self.notice = Some(super::send::trouble_text(&trouble)),
        }
    }

    fn open_in_terminal(&mut self, file: &Pending) {
        let key = match (&self.opening.editor, file.text) {
            (_, false) => "open_text_only",
            (None, true) => "open_no_editor",
            (Some(editor), true) => match editor_command(editor, &file.path) {
                Some(command) => {
                    self.opening.command = Some(command);
                    "open_in_terminal"
                }
                None => "open_no_editor",
            },
        };
        self.notice = Some(t!(key).into_owned());
    }
}

/// `editor 'path'`, with the path quoted so that nothing in it is read as shell syntax. `None`
/// if either holds a control character, which could run the line before the user reads it.
fn editor_command(editor: &str, path: &Path) -> Option<String> {
    let editor = editor.trim();
    let path = path.to_str()?;
    if editor.is_empty() || editor.chars().chain(path.chars()).any(char::is_control) {
        return None;
    }
    Some(format!("{editor} '{}'", path.replace('\'', r"'\''")))
}

#[cfg(test)]
mod tests;
