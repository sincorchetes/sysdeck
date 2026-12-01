//! The panel: one terminal session and the keys that drive it.

use std::borrow::Cow;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Frame, layout::Rect, widgets::Paragraph};
use rust_i18n::t;
use sysdeck_panel::{Focus, Job, Message, PanelView, Shortcut, ShortcutGroup};

use crate::{
    ID, draw, keys,
    pump::{self, Event, Kind},
    screen::Screen,
    session::{Session, Size, Spawner},
};

/// Typed first, it says the next key is for the panel and not for the program.
const LEADER: char = 'b';
/// Lines `Shift+PageUp` moves when the window is small; otherwise a page.
const MIN_SCROLL: usize = 1;

enum State {
    /// Not started: the panel was never opened.
    Idle,
    Live(Box<Live>),
    /// The program ended on its own or the panel was told it had.
    Ended,
    /// The program could not be started; carries the reason.
    Failed(String),
}

struct Live {
    session: Box<dyn Session>,
    screen: Screen,
}

pub struct Terminal {
    spawner: Box<dyn Spawner>,
    state: State,
    /// Which start of the program the messages in flight belong to.
    generation: u64,
    leader_pressed: bool,
    release_focus: bool,
    /// Size of the area last drawn, so a restart opens at the size it will have.
    size: Size,
}

impl Terminal {
    pub fn new(spawner: Box<dyn Spawner>) -> Self {
        Self {
            spawner,
            state: State::Idle,
            generation: 0,
            leader_pressed: false,
            release_focus: false,
            size: Size::DEFAULT,
        }
    }

    fn start(&mut self) -> Vec<Job> {
        self.generation += 1;
        match self.spawner.spawn(self.size) {
            Ok(spawned) => {
                self.state = State::Live(Box::new(Live {
                    session: spawned.session,
                    screen: Screen::new(self.size),
                }));
                vec![pump::job(spawned.output, self.generation)]
            }
            Err(error) => {
                self.state = State::Failed(error.to_string());
                vec![]
            }
        }
    }

    fn after_leader(&mut self, key: KeyEvent) {
        self.leader_pressed = false;
        match key.code {
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Esc => self.release_focus = true,
            KeyCode::Char(LEADER) => self.send(&[0x02]),
            _ => {}
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        if let State::Live(live) = &mut self.state {
            live.screen.follow();
            // A failed write means the program is gone; the reader reports that.
            let _ = live.session.write_all(bytes);
        }
    }

    /// What the user typed, as the program expects it.
    fn forward(&mut self, key: KeyEvent) {
        let State::Live(live) = &self.state else {
            return;
        };
        let application_cursor = live.screen.view().application_cursor();
        if let Some(bytes) = keys::encode(key, application_cursor) {
            self.send(&bytes);
        }
    }

    /// `Shift+PageUp` and `Shift+PageDown` move through the history; a plain `PageUp`
    /// belongs to the program.
    fn scroll_if_shifted(&mut self, key: KeyEvent) -> bool {
        key.modifiers.contains(KeyModifiers::SHIFT) && self.scroll(key)
    }

    fn scroll(&mut self, key: KeyEvent) -> bool {
        let State::Live(live) = &mut self.state else {
            return false;
        };
        let page = usize::from(live.screen.size().rows)
            .saturating_sub(1)
            .max(MIN_SCROLL);
        match key.code {
            KeyCode::PageUp => live.screen.scroll_back(page),
            KeyCode::PageDown => live.screen.scroll_forward(page),
            _ => return false,
        }
        true
    }
}

fn is_leader(key: KeyEvent) -> bool {
    key.code == KeyCode::Char(LEADER) && key.modifiers == KeyModifiers::CONTROL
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
        match self.state {
            State::Live(_) => t!("help_live"),
            _ => t!("help_ended"),
        }
    }

    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![
            ShortcutGroup::new(
                t!("keys_terminal"),
                vec![
                    Shortcut::new("Ctrl+B h/Esc", t!("key_leave")),
                    Shortcut::new("Ctrl+B Ctrl+B", t!("key_literal")),
                    Shortcut::new("Shift+PgUp/PgDn", t!("key_scroll")),
                ],
            ),
            ShortcutGroup::new(
                t!("keys_ended"),
                vec![Shortcut::new("Enter/r", t!("key_restart"))],
            ),
        ]
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.start()
    }

    /// While the program runs it gets every key; once it ended the shell takes them back.
    fn captures_text(&self) -> bool {
        matches!(self.state, State::Live(_))
    }

    fn handle_key(&mut self, code: KeyCode, _focus: Focus) -> Vec<Job> {
        let restart = matches!(code, KeyCode::Enter | KeyCode::Char('r'));
        if restart && !matches!(self.state, State::Live(_)) {
            return self.start();
        }
        vec![]
    }

    fn handle_key_event(&mut self, key: KeyEvent, focus: Focus) -> Vec<Job> {
        if !matches!(self.state, State::Live(_)) {
            return self.handle_key(key.code, focus);
        }
        if self.leader_pressed {
            self.after_leader(key);
        } else if is_leader(key) {
            self.leader_pressed = true;
        } else if !self.scroll_if_shifted(key) {
            self.forward(key);
        }
        vec![]
    }

    fn take_focus_release(&mut self) -> bool {
        std::mem::take(&mut self.release_focus)
    }

    fn apply(&mut self, message: Message) {
        let Ok(event) = message.downcast::<Event>() else {
            return;
        };
        if event.generation != self.generation {
            return;
        }
        match (event.kind, &mut self.state) {
            (Kind::Output(bytes), State::Live(live)) => live.screen.feed(&bytes),
            (Kind::Ended, State::Live(_)) => self.state = State::Ended,
            _ => {}
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.size = Size::clamped(area.height, area.width);
        match &mut self.state {
            State::Live(live) => {
                if live.screen.size() != self.size {
                    // A refused resize means the program is gone; the reader says so.
                    let _ = live.session.resize(self.size);
                    live.screen.resize(self.size);
                }
                draw::render(live.screen.view(), frame.buffer_mut(), area);
            }
            State::Idle => {}
            State::Ended => frame.render_widget(Paragraph::new(t!("ended")), area),
            State::Failed(error) => {
                frame.render_widget(Paragraph::new(t!("failed", error = error)), area);
            }
        }
    }
}

#[cfg(test)]
mod tests;
