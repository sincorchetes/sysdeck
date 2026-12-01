//! One pane: a program in a terminal, or what is left of it.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Frame, layout::Rect, widgets::Paragraph};
use rust_i18n::t;
use sysdeck_panel::Job;

use crate::{
    draw, keys,
    layout::PaneId,
    pump::{self, Kind},
    screen::Screen,
    session::{Session, Size, Spawner},
};

/// Least lines `Shift+PageUp` moves.
const MIN_SCROLL: usize = 1;

enum State {
    /// Not started yet.
    Idle,
    Live(Box<Live>),
    Ended,
    /// The program could not be started; carries the reason.
    Failed(String),
}

struct Live {
    session: Box<dyn Session>,
    screen: Screen,
}

pub struct Pane {
    state: State,
    /// Which start of the program the messages in flight belong to.
    generation: u64,
    /// Size of the area last drawn, so a restart opens at the size it will have.
    size: Size,
}

impl Pane {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            generation: 0,
            size: Size::DEFAULT,
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self.state, State::Live(_))
    }

    /// Starts (or restarts) the program. Dropping a previous session ends its program.
    pub fn start(&mut self, spawner: &dyn Spawner, id: PaneId) -> Vec<Job> {
        self.generation += 1;
        match spawner.spawn(self.size) {
            Ok(spawned) => {
                self.state = State::Live(Box::new(Live {
                    session: spawned.session,
                    screen: Screen::new(self.size),
                }));
                vec![pump::job(spawned.output, id, self.generation)]
            }
            Err(error) => {
                self.state = State::Failed(error.to_string());
                vec![]
            }
        }
    }

    /// Output or the end of the program. What comes from an earlier start is stale.
    /// Says whether this was the end of the running program.
    pub fn apply(&mut self, generation: u64, kind: Kind) -> bool {
        if generation != self.generation {
            return false;
        }
        match (kind, &mut self.state) {
            (Kind::Output(bytes), State::Live(live)) => live.screen.feed(&bytes),
            (Kind::Ended, State::Live(_)) => {
                self.state = State::Ended;
                return true;
            }
            _ => {}
        }
        false
    }

    pub fn send(&mut self, bytes: &[u8]) {
        if let State::Live(live) = &mut self.state {
            live.screen.follow();
            // A failed write means the program is gone; the reader reports that.
            let _ = live.session.write_all(bytes);
        }
    }

    /// What the user typed, as the program expects it.
    pub fn forward(&mut self, key: KeyEvent) {
        let State::Live(live) = &self.state else {
            return;
        };
        let application_cursor = live.screen.view().application_cursor();
        if let Some(bytes) = keys::encode(key, application_cursor) {
            self.send(&bytes);
        }
    }

    /// `Shift+PageUp` and `Shift+PageDown` move through the history; a plain `PageUp`
    /// belongs to the program. Says whether the key was one of them.
    pub fn scroll(&mut self, key: KeyEvent) -> bool {
        let State::Live(live) = &mut self.state else {
            return false;
        };
        if !key.modifiers.contains(KeyModifiers::SHIFT) {
            return false;
        }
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

    /// Moves through the history by `lines`, towards older output when `up`.
    pub fn scroll_by(&mut self, up: bool, lines: usize) {
        if let State::Live(live) = &mut self.state {
            if up {
                live.screen.scroll_back(lines);
            } else {
                live.screen.scroll_forward(lines);
            }
        }
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect) {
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
