//! The panel: a workspace of tabs and panes, and the keys that drive it.

use std::borrow::Cow;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Message, PanelView, Shortcut, ShortcutGroup};

use crate::{
    ID,
    layout::Direction,
    pump::Event,
    session::Spawner,
    workspace::{Heading, Workspace},
};

/// Typed first, it says the next key is for the panel and not for the program.
const LEADER: char = 'b';
/// Lines the history moves for each notch of the mouse wheel.
const WHEEL_LINES: usize = 3;

pub struct Terminal {
    workspace: Workspace,
    leader_pressed: bool,
    release_focus: bool,
    toggle_sidebar: bool,
    /// What the user selected and let go of, until the shell takes it to the clipboard.
    clipboard: Option<String>,
}

impl Terminal {
    pub fn new(spawner: Box<dyn Spawner>, scrollback: usize) -> Self {
        Self {
            workspace: Workspace::new(spawner, scrollback),
            leader_pressed: false,
            release_focus: false,
            toggle_sidebar: false,
            clipboard: None,
        }
    }

    /// The key that follows the leader. Anything that is not a command is dropped.
    fn command(&mut self, key: KeyEvent) -> Vec<Job> {
        match key.code {
            KeyCode::Esc => self.release_focus = true,
            KeyCode::Char('m') => self.toggle_sidebar = true,
            KeyCode::Char('h') | KeyCode::Left => self.move_focus(Heading::Left),
            KeyCode::Char('j') | KeyCode::Down => self.move_focus(Heading::Down),
            KeyCode::Char('k') | KeyCode::Up => self.move_focus(Heading::Up),
            KeyCode::Char('l') | KeyCode::Right => self.move_focus(Heading::Right),
            KeyCode::Char(LEADER) => self.send_to_program(&[0x02]),
            KeyCode::Char('c') => return self.workspace.new_tab(),
            KeyCode::Char('n') => self.workspace.next_tab(),
            KeyCode::Char('p') => self.workspace.prev_tab(),
            KeyCode::Char('-') => return self.workspace.split(Direction::Rows),
            KeyCode::Char('|' | '\\') => return self.workspace.split(Direction::Columns),
            KeyCode::Char('o') => self.workspace.next_pane(),
            KeyCode::Char('x') => self.workspace.close_focused(),
            KeyCode::Char('/') => self.search(),
            _ => {}
        }
        vec![]
    }

    fn search(&mut self) {
        if let Some(pane) = self.workspace.focused_pane() {
            pane.start_search();
        }
    }

    /// Moves to the pane next to this one. With none that way, going left leaves the
    /// terminal for the sidebar, which is what is on its left.
    fn move_focus(&mut self, heading: Heading) {
        if !self.workspace.focus_toward(heading) && heading == Heading::Left {
            self.release_focus = true;
        }
    }

    fn send_to_program(&mut self, bytes: &[u8]) {
        if let Some(pane) = self.workspace.focused_pane() {
            pane.send(bytes);
        }
    }

    /// A key for the program in the focused pane, or for restarting it if it is gone.
    fn type_into_pane(&mut self, key: KeyEvent) -> Vec<Job> {
        let Some(pane) = self.workspace.focused_pane() else {
            return vec![];
        };
        if !pane.is_live() {
            let restart = matches!(key.code, KeyCode::Enter | KeyCode::Char('r'));
            return if restart {
                self.workspace.restart_focused()
            } else {
                vec![]
            };
        }
        if !pane.scroll(key) {
            pane.forward(key);
        }
        vec![]
    }
}

fn is_leader(key: KeyEvent) -> bool {
    key.code == KeyCode::Char(LEADER) && key.modifiers == KeyModifiers::CONTROL
}

fn shortcut_groups() -> Vec<ShortcutGroup> {
    vec![
        ShortcutGroup::new(
            t!("keys_terminal"),
            vec![
                Shortcut::new("Ctrl+B Esc", t!("key_leave")),
                Shortcut::new("Ctrl+B m", t!("key_modules")),
                Shortcut::new("Ctrl+B Ctrl+B", t!("key_literal")),
                Shortcut::new("Shift+PgUp/PgDn", t!("key_scroll")),
                Shortcut::new("Ctrl+B /", t!("key_search")),
                Shortcut::new("Wheel", t!("key_wheel")),
                Shortcut::new("Click", t!("key_click")),
                Shortcut::new("Drag", t!("key_select")),
                Shortcut::new("Alt+Drag", t!("key_select_own")),
                Shortcut::new("Ctrl+Click", t!("key_open_link")),
                Shortcut::new("Drag ┃", t!("key_resize")),
            ],
        ),
        ShortcutGroup::new(
            t!("keys_layout"),
            vec![
                Shortcut::new("Ctrl+B c", t!("key_new_tab")),
                Shortcut::new("Ctrl+B n/p", t!("key_switch_tab")),
                Shortcut::new("Ctrl+B -", t!("key_split_rows")),
                Shortcut::new("Ctrl+B |", t!("key_split_columns")),
                Shortcut::new("Ctrl+B h/j/k/l", t!("key_move")),
                Shortcut::new("Ctrl+B o", t!("key_next_pane")),
                Shortcut::new("Ctrl+B x", t!("key_close_pane")),
            ],
        ),
        ShortcutGroup::new(
            t!("keys_ended"),
            vec![Shortcut::new("Enter/r", t!("key_restart"))],
        ),
    ]
}

impl PanelView for Terminal {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> Cow<'static, str> {
        t!("title")
    }

    fn icon(&self) -> &'static str {
        "\u{f489}"
    }

    fn help(&self) -> Cow<'static, str> {
        t!("help_live")
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        shortcut_groups()
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.workspace.open()
    }

    /// Once started the panel takes every key, those for a program that ended included:
    /// the way out is the leader, as with a running one.
    fn captures_text(&self) -> bool {
        self.workspace.is_open()
    }

    fn handle_key_event(&mut self, key: KeyEvent, _focus: Focus) -> Vec<Job> {
        if self.leader_pressed {
            self.leader_pressed = false;
            return self.command(key);
        }
        if let Some(pane) = self
            .workspace
            .focused_pane()
            .filter(|pane| pane.is_searching())
        {
            pane.search_key(key);
            return vec![];
        }
        if is_leader(key) {
            self.leader_pressed = true;
            return vec![];
        }
        self.type_into_pane(key)
    }

    fn take_sidebar_toggle(&mut self) -> bool {
        std::mem::take(&mut self.toggle_sidebar)
    }

    fn takes_paste(&self) -> bool {
        self.workspace.is_open()
    }

    fn paste(&mut self, text: &str) {
        self.leader_pressed = false;
        if let Some(pane) = self.workspace.focused_pane() {
            pane.paste(text);
        }
    }

    fn wants_mouse(&self) -> bool {
        self.workspace.is_open()
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) -> Vec<Job> {
        if self.workspace.resize_mouse(mouse) || self.workspace.report_mouse(mouse) {
            return vec![];
        }
        let (column, row) = (mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if !self.workspace.click_link(mouse) && !self.workspace.click_tab(column, row) {
                    self.workspace.press_at(column, row);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => self.workspace.drag_to(column, row),
            MouseEventKind::Up(MouseButton::Left) => {
                if let Some(text) = self.workspace.release() {
                    self.clipboard = Some(text);
                }
            }
            MouseEventKind::ScrollUp => {
                self.workspace.scroll_at(column, row, true, WHEEL_LINES);
            }
            MouseEventKind::ScrollDown => {
                self.workspace.scroll_at(column, row, false, WHEEL_LINES);
            }
            _ => {}
        }
        vec![]
    }

    fn take_focus_release(&mut self) -> bool {
        std::mem::take(&mut self.release_focus)
    }

    fn take_clipboard(&mut self) -> Option<String> {
        self.clipboard.take()
    }

    /// In a tab of its own, so it is never typed into a program that is running, and only once
    /// its shell has finished starting. Nothing that could run it (a line break or any other
    /// control character) is written.
    fn type_command(&mut self, command: &str) -> Option<Vec<Job>> {
        if command.chars().any(char::is_control) {
            return None;
        }
        let tabs = self.workspace.tab_count();
        let mut jobs = self.workspace.new_tab();
        if self.workspace.tab_count() == tabs {
            return None;
        }
        jobs.push(self.workspace.type_when_ready(command.as_bytes())?);
        Some(jobs)
    }

    fn apply(&mut self, message: Message) {
        if let Ok(event) = message.downcast::<Event>()
            && self.workspace.apply(*event)
        {
            self.release_focus = true;
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.workspace.draw(frame, area);
    }
}

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod mouse_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod report_tests;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod tests;
