use std::{
    borrow::Cow,
    path::{Path, PathBuf},
};

use crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;

use crate::{
    attach::Attach,
    job::{Job, Message},
    shortcuts::ShortcutGroup,
};

/// Which part of the screen receives the navigation keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Work,
}

/// One section of the sidebar and the work area that goes with it.
///
/// The shell draws the sidebar entry, the bordered block and the help line; the panel
/// draws what goes inside the block and keeps its own state, scroll offset included.
pub trait PanelView {
    /// Stable name that routes messages to this panel; unique among panels.
    fn id(&self) -> &'static str;

    /// Localized title.
    fn title(&self) -> Cow<'static, str>;

    /// Nerd Font icon.
    fn icon(&self) -> &'static str;

    /// The help line shown while the work area has the focus.
    fn help(&self) -> Cow<'static, str> {
        t!("help_work")
    }

    /// Every key the panel answers to right now, grouped, for the help modal (`?`). The
    /// line at the bottom stays the short version; this is the whole list, and it may
    /// depend on what the panel is showing. A panel that says nothing is told so.
    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![]
    }

    /// Work to start when the program starts.
    fn on_start(&mut self) -> Vec<Job> {
        vec![]
    }

    /// Work to start the first time the panel is selected.
    fn on_open(&mut self) -> Vec<Job> {
        vec![]
    }

    /// Whether the panel is taking over the keyboard (typed text for a filter, or a
    /// detail view that closes on `Esc`). While it is, and the work area has the focus,
    /// the shell sends it every key, `q` and `Esc` included.
    fn captures_text(&self) -> bool {
        false
    }

    /// A key the shell did not take for itself, with the focus it arrived under.
    fn handle_key(&mut self, _code: KeyCode, _focus: Focus) -> Vec<Job> {
        vec![]
    }

    /// The same key press with its modifiers, for a panel that needs them (a terminal
    /// forwards `Ctrl+C` to its program). Most panels do not, so by default the
    /// modifiers are dropped and the key goes to [`PanelView::handle_key`].
    fn handle_key_event(&mut self, key: KeyEvent, focus: Focus) -> Vec<Job> {
        self.handle_key(key.code, focus)
    }

    /// Whether the panel asked, with the last key it got, to give the focus back to the
    /// sidebar. A panel that takes every key (a terminal) has no other way to leave, as
    /// the shell no longer sees `Esc` or `h`. Reading it clears the request.
    fn take_focus_release(&mut self) -> bool {
        false
    }

    /// Whether the panel asked, with the last key it got, to hide the module list and have
    /// the whole screen, or to bring the list back. Reading it clears the request.
    fn take_sidebar_toggle(&mut self) -> bool {
        false
    }

    /// Whether the panel takes pasted text whole while the work area has the focus, instead
    /// of as keys typed one by one.
    fn takes_paste(&self) -> bool {
        false
    }

    /// Text pasted by the user. Only sent while [`PanelView::takes_paste`] is true.
    fn paste(&mut self, _text: &str) {}

    /// Whether the panel wants mouse events inside its work area. The shell takes the clicks
    /// on the module list and on the keys of the help line itself, and sends the panel only
    /// the rest, in the area it drew. A panel shown alone (the terminal, the launcher) is the
    /// only case where the mouse is captured because of this answer.
    fn wants_mouse(&self) -> bool {
        false
    }

    /// A mouse event, in screen coordinates (the panel remembers where it drew). Only
    /// sent while [`PanelView::wants_mouse`] is true.
    fn handle_mouse(&mut self, _mouse: MouseEvent) -> Vec<Job> {
        vec![]
    }

    /// The lines of a NixOS configuration that match what this panel shows now, for the user to
    /// read and copy. `None` when it has none: nothing to set, or not a declarative system.
    fn nixos(&self) -> Option<String> {
        None
    }

    /// Why `nixos` has nothing, when there is something to tell the user: a setting that the
    /// system already keeps by itself, so it needs no line in the configuration. Shown in place
    /// of the general answer, which is that the module has nothing to show.
    fn nixos_note(&self) -> Option<Cow<'static, str>> {
        None
    }

    /// Text the user asked the panel to copy, which the shell puts on the host terminal's
    /// clipboard. Reading it clears it. Only what the user asked for comes this way.
    fn take_clipboard(&mut self) -> Option<String> {
        None
    }

    /// Asked once when the panel is opened as a launcher, a small window with nothing but a
    /// search line and the results: the panel draws itself that way from then on.
    fn show_compact(&mut self) {}

    /// Whether an application was started since this was last asked, which closes a launcher.
    fn take_launched(&mut self) -> bool {
        false
    }

    /// A command the user asked to have written in a terminal, for them to run. Reading it
    /// clears it. It is only written, never run.
    fn take_command(&mut self) -> Option<String> {
        None
    }

    /// Writes a command in a new terminal without running it, if this panel is a terminal and
    /// can: `None` otherwise.
    fn type_command(&mut self, _command: &str) -> Option<Vec<Job>> {
        None
    }

    /// A package file the user asked to install, which the shell takes to the panel that
    /// installs packages. Reading it clears it.
    fn take_package_file(&mut self) -> Option<String> {
        None
    }

    /// Starts installing a package file, asking before anything is changed, if this panel
    /// installs packages: `None` otherwise.
    fn open_package_file(&mut self, _path: &str) -> Option<Vec<Job>> {
        None
    }

    /// A unit whose log the user asked to see, which the shell takes to the panel that shows
    /// the journal. Reading it clears it.
    fn take_log_unit(&mut self) -> Option<String> {
        None
    }

    /// Shows the log of a unit, if this panel shows the journal: `None` otherwise.
    fn open_unit_log(&mut self, _unit: &str) -> Option<Vec<Job>> {
        None
    }

    /// A path the user asked to see in its folder, which the shell takes to the panel that
    /// shows files. It is an absolute path the panel has just looked at. Reading it clears it.
    fn take_reveal(&mut self) -> Option<PathBuf> {
        None
    }

    /// Shows a path in its folder, with the cursor on it, if this panel shows files: `None`
    /// otherwise, or when the path is not absolute or has `..` in it.
    fn reveal(&mut self, _path: &Path) -> Option<Vec<Job>> {
        None
    }

    /// A stream to show in the Terminal (the console of a machine), once; the shell takes it there.
    fn take_stream(&mut self) -> Option<Attach> {
        None
    }

    /// Shows a stream in a tab of its own, if this panel is a terminal and has room; otherwise
    /// the stream is given back.
    fn open_stream(&mut self, attach: Attach) -> Result<Vec<Job>, Attach> {
        Err(attach)
    }

    /// A message from one of this panel's jobs.
    fn apply(&mut self, _message: Message) {}

    /// Whether messages tagged with `panel` are for this panel: its own id, and those of the
    /// panels it holds, if it holds any (see `Tabbed`).
    fn owns(&self, panel: &str) -> bool {
        self.id() == panel
    }

    /// A message tagged with `panel`, which this panel [`owns`](PanelView::owns). A panel that
    /// holds others hands it to the right one; the rest take it as their own.
    fn apply_to(&mut self, _panel: &str, message: Message) {
        self.apply(message);
    }

    /// Draws the content inside the block the shell drew around `area`.
    fn draw(&mut self, frame: &mut Frame, area: Rect);
}

#[cfg(test)]
mod tests;
