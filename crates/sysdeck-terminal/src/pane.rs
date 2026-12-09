//! One pane: a program in a terminal, or what is left of it.

use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Frame, layout::Rect, widgets::Paragraph};
use rust_i18n::t;
use sysdeck_panel::Job;

use crate::{
    draw, keys,
    layout::PaneId,
    paste,
    pump::{self, Kind},
    screen::Screen,
    selection::{Cell, Selection},
    session::{Session, Size, Spawner},
};

/// Least lines `Shift+PageUp` moves.
const MIN_SCROLL: usize = 1;
/// How long a program has to be silent to be taken as waiting for what is typed. A shell may
/// greet with other programs that read the terminal (CachyOS runs one like fastfetch).
const QUIET: Duration = Duration::from_secs(1);

/// Text to be typed once the program is ready.
struct Waiting {
    bytes: Vec<u8>,
    /// When the program last wrote; `None` until it does.
    heard: Option<Instant>,
}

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
    selection: Option<Selection>,
}

pub struct Pane {
    state: State,
    /// Which start of the program the messages in flight belong to.
    generation: u64,
    /// Size of the area last drawn, so a restart opens at the size it will have.
    size: Size,
    waiting: Option<Waiting>,
    /// The area last drawn, to tell which cell of the screen the mouse is on.
    area: Rect,
}

/// The cell of a screen of `size` drawn at `area` that is under the mouse. What is
/// outside the area counts as the nearest edge, so a drag that leaves the pane keeps
/// selecting up to its border.
fn cell_at(area: Rect, size: Size, column: u16, row: u16) -> Cell {
    Cell {
        row: row.saturating_sub(area.y).min(size.rows - 1),
        col: column.saturating_sub(area.x).min(size.cols - 1),
    }
}

impl Pane {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            generation: 0,
            size: Size::DEFAULT,
            area: Rect::default(),
            waiting: None,
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self.state, State::Live(_))
    }

    /// Starts (or restarts) the program. Dropping a previous session ends its program.
    pub fn start(&mut self, spawner: &dyn Spawner, id: PaneId) -> Vec<Job> {
        self.generation += 1;
        self.waiting = None;
        match spawner.spawn(self.size) {
            Ok(spawned) => {
                self.state = State::Live(Box::new(Live {
                    session: spawned.session,
                    screen: Screen::new(self.size),
                    selection: None,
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
            (Kind::Output(bytes), State::Live(live)) => {
                // The selection stays on its cells: it only lives while the button is
                // held, and a program that redraws all the time must not undo it.
                live.screen.feed(&bytes);
                let replies = live.screen.take_replies();
                if !replies.is_empty() {
                    let _ = live.session.write_all(&replies);
                }
                if let Some(waiting) = &mut self.waiting {
                    waiting.heard = Some(Instant::now());
                }
            }
            (Kind::Ended, State::Live(_)) => {
                self.waiting = None;
                self.state = State::Ended;
                return true;
            }
            (Kind::Tick { last }, State::Live(_)) => self.type_waiting(last),
            _ => {}
        }
        false
    }

    /// Leaves text to be typed when the program has written something and gone quiet.
    pub fn type_when_ready(&mut self, bytes: &[u8]) -> Option<u64> {
        self.is_live().then(|| {
            self.waiting = Some(Waiting {
                bytes: bytes.to_vec(),
                heard: None,
            });
            self.generation
        })
    }

    /// At the last tick it is typed even if the program still writes, and dropped if it never
    /// wrote.
    fn type_waiting(&mut self, last: bool) {
        let ready = self
            .waiting
            .as_ref()
            .and_then(|w| w.heard)
            .is_some_and(|heard| last || heard.elapsed() >= QUIET);
        if ready && let Some(waiting) = self.waiting.take() {
            self.send(&waiting.bytes);
        } else if last {
            self.waiting = None;
        }
    }

    /// Pasted text, marked as such for a program that asked to be told.
    pub fn paste(&mut self, text: &str) {
        if let State::Live(live) = &self.state {
            let bytes = paste::bytes(text, live.screen.view().bracketed_paste());
            self.send(&bytes);
        }
    }

    pub fn send(&mut self, bytes: &[u8]) {
        if let State::Live(live) = &mut self.state {
            live.selection = None;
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
            // Whoever types takes over: nothing is slipped in between.
            self.waiting = None;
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
        live.selection = None;
        true
    }

    /// Moves through the history by `lines`, towards older output when `up`.
    pub fn scroll_by(&mut self, up: bool, lines: usize) {
        if let State::Live(live) = &mut self.state {
            live.selection = None;
            if up {
                live.screen.scroll_back(lines);
            } else {
                live.screen.scroll_forward(lines);
            }
        }
    }

    /// The mouse went down: a new selection starts there and the old one is gone.
    pub fn begin_selection(&mut self, column: u16, row: u16) {
        let area = self.area;
        if let State::Live(live) = &mut self.state {
            let at = cell_at(area, live.screen.size(), column, row);
            live.selection = Some(Selection::start(at));
        }
    }

    /// The mouse moved with the button down.
    pub fn extend_selection(&mut self, column: u16, row: u16) {
        let area = self.area;
        if let State::Live(live) = &mut self.state
            && let Some(selection) = &mut live.selection
        {
            selection.extend(cell_at(area, live.screen.size(), column, row));
        }
    }

    pub fn clear_selection(&mut self) {
        if let State::Live(live) = &mut self.state {
            live.selection = None;
        }
    }

    /// What is selected, as text.
    pub fn selected_text(&self) -> Option<String> {
        let State::Live(live) = &self.state else {
            return None;
        };
        live.selection.as_ref()?.text(live.screen.view())
    }

    pub fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.size = Size::clamped(area.height, area.width);
        self.area = area;
        match &mut self.state {
            State::Live(live) => {
                if live.screen.size() != self.size {
                    // A refused resize means the program is gone; the reader says so.
                    let _ = live.session.resize(self.size);
                    live.screen.resize(self.size);
                    live.selection = None;
                }
                draw::render(live.screen.view(), frame.buffer_mut(), area);
                if let Some(selection) = &live.selection {
                    selection.paint(frame.buffer_mut(), area, live.screen.size());
                }
            }
            State::Idle => {}
            State::Ended => frame.render_widget(Paragraph::new(t!("ended")), area),
            State::Failed(error) => {
                frame.render_widget(Paragraph::new(t!("failed", error = error)), area);
            }
        }
    }
}
