use std::{
    io::{self, Cursor, Read},
    sync::{Arc, Mutex},
};

use ratatui::{Terminal as Backend, backend::TestBackend};

use super::*;
use crate::{
    layout::PaneId,
    pump::Kind,
    session::{Session, Size, Spawned},
};

#[derive(Default)]
pub(super) struct Record {
    pub(super) written: Vec<u8>,
    pub(super) resizes: Vec<Size>,
    pub(super) spawns: Vec<Size>,
    /// The folder each program was started in.
    pub(super) started_in: Vec<Option<std::path::PathBuf>>,
    /// What the programs say of themselves, for the tests that ask.
    pub(super) folder: Option<std::path::PathBuf>,
    pub(super) title: Option<String>,
    pub(super) dropped: usize,
    /// The addresses that were handed to the program that opens them.
    pub(super) opened: Vec<String>,
}

pub(super) type Shared = Arc<Mutex<Record>>;

struct FakeSession(Shared);

impl Session for FakeSession {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.lock().unwrap().written.extend(bytes);
        Ok(())
    }

    fn resize(&mut self, size: Size) -> io::Result<()> {
        self.0.lock().unwrap().resizes.push(size);
        Ok(())
    }

    fn directory(&self) -> Option<std::path::PathBuf> {
        self.0.lock().unwrap().folder.clone()
    }

    fn title(&self) -> Option<String> {
        self.0.lock().unwrap().title.clone()
    }
}

impl Drop for FakeSession {
    fn drop(&mut self) {
        self.0.lock().unwrap().dropped += 1;
    }
}

struct FakeSpawner(Shared, bool);

impl Spawner for FakeSpawner {
    fn spawn(&self, size: Size, directory: Option<&std::path::Path>) -> io::Result<Spawned> {
        let mut record = self.0.lock().unwrap();
        record.spawns.push(size);
        record.started_in.push(directory.map(Into::into));
        drop(record);
        if !self.1 {
            return Err(io::Error::other("no shell"));
        }
        let output: Box<dyn Read + Send> = Box::new(Cursor::new(Vec::new()));
        Ok(Spawned {
            session: Box::new(FakeSession(Arc::clone(&self.0))),
            output,
        })
    }

    fn open_link(&self, url: &str) -> io::Result<()> {
        self.0.lock().unwrap().opened.push(url.to_owned());
        Ok(())
    }
}

pub(super) fn terminal(works: bool) -> (Terminal, Shared) {
    let record = Shared::default();
    let spawner = FakeSpawner(Arc::clone(&record), works);
    let terminal = Terminal::new(Box::new(spawner), crate::screen::SCROLLBACK_LINES);
    (terminal, record)
}

pub(super) fn opened() -> (Terminal, Shared) {
    let (mut terminal, record) = terminal(true);
    assert_eq!(terminal.on_open().len(), 1);
    (terminal, record)
}

pub(super) fn press(terminal: &mut Terminal, code: KeyCode, mods: KeyModifiers) -> usize {
    terminal
        .handle_key_event(KeyEvent::new(code, mods), Focus::Work)
        .len()
}

/// The leader and then a key, as the user types them.
pub(super) fn command(terminal: &mut Terminal, code: KeyCode) -> usize {
    press(terminal, KeyCode::Char('b'), KeyModifiers::CONTROL);
    press(terminal, code, KeyModifiers::NONE)
}

/// Output or the end of the first start of the first pane.
pub(super) fn output(terminal: &mut Terminal, generation: u64, kind: Kind) {
    output_of(terminal, 1, generation, kind);
}

pub(super) fn output_of(terminal: &mut Terminal, pane: PaneId, generation: u64, kind: Kind) {
    terminal.apply(Box::new(Event {
        pane,
        generation,
        kind,
    }));
}

pub(super) fn text(terminal: &mut Terminal, width: u16, height: u16) -> String {
    let mut backend = Backend::new(TestBackend::new(width, height)).unwrap();
    backend.draw(|f| terminal.draw(f, f.area())).unwrap();
    let buffer = backend.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn nothing_starts_until_the_panel_is_opened() {
    let (terminal, record) = terminal(true);
    assert!(record.lock().unwrap().spawns.is_empty());
    assert!(!terminal.captures_text());
}

#[test]
fn opening_starts_the_program_and_takes_the_keyboard() {
    let (terminal, record) = opened();
    assert_eq!(record.lock().unwrap().spawns, [Size::DEFAULT]);
    assert!(terminal.captures_text());
}

#[test]
fn typed_keys_reach_the_program_with_their_modifiers() {
    let (mut terminal, record) = opened();
    press(&mut terminal, KeyCode::Char('l'), KeyModifiers::NONE);
    press(&mut terminal, KeyCode::Char('c'), KeyModifiers::CONTROL);
    press(&mut terminal, KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(record.lock().unwrap().written, b"l\x03\x1b[A");
}

#[test]
fn the_leader_then_h_gives_the_focus_back_and_sends_nothing() {
    let (mut terminal, record) = opened();
    press(&mut terminal, KeyCode::Char('b'), KeyModifiers::CONTROL);
    assert!(!terminal.take_focus_release());
    press(&mut terminal, KeyCode::Char('h'), KeyModifiers::NONE);
    assert!(terminal.take_focus_release());
    assert!(!terminal.take_focus_release());
    assert!(record.lock().unwrap().written.is_empty());
}

#[test]
fn the_leader_twice_sends_a_literal_ctrl_b() {
    let (mut terminal, record) = opened();
    press(&mut terminal, KeyCode::Char('b'), KeyModifiers::CONTROL);
    press(&mut terminal, KeyCode::Char('b'), KeyModifiers::CONTROL);
    assert_eq!(record.lock().unwrap().written, [2]);
}

#[test]
fn an_unknown_key_after_the_leader_is_dropped_and_the_leader_is_spent() {
    let (mut terminal, record) = opened();
    press(&mut terminal, KeyCode::Char('b'), KeyModifiers::CONTROL);
    press(&mut terminal, KeyCode::Char('z'), KeyModifiers::NONE);
    press(&mut terminal, KeyCode::Char('a'), KeyModifiers::NONE);
    assert_eq!(record.lock().unwrap().written, b"a");
}

#[test]
fn output_is_drawn_and_a_resize_reaches_the_program() {
    let (mut terminal, record) = opened();
    output(&mut terminal, 1, Kind::Output(b"hello\r\nworld".to_vec()));
    let screen = text(&mut terminal, 20, 5);
    assert!(screen.starts_with("hello"), "{screen}");
    assert!(screen.contains("world"));
    assert_eq!(record.lock().unwrap().resizes, [Size::clamped(5, 20)]);
    text(&mut terminal, 20, 5);
    assert_eq!(
        record.lock().unwrap().resizes.len(),
        1,
        "same size, no resize"
    );
}

#[test]
fn shift_page_up_scrolls_the_history_and_typing_goes_back_to_the_screen() {
    let (mut terminal, record) = opened();
    let lines: String = (0..60).map(|n| format!("row{n}\r\n")).collect();
    output(&mut terminal, 1, Kind::Output(lines.into_bytes()));
    text(&mut terminal, 20, 5);
    press(&mut terminal, KeyCode::PageUp, KeyModifiers::SHIFT);
    press(&mut terminal, KeyCode::PageUp, KeyModifiers::SHIFT);
    let two_pages_up = text(&mut terminal, 20, 5);
    assert!(!two_pages_up.contains("row59"), "{two_pages_up}");
    press(&mut terminal, KeyCode::PageDown, KeyModifiers::SHIFT);
    let one_page_up = text(&mut terminal, 20, 5);
    assert_ne!(one_page_up, two_pages_up);
    assert!(!one_page_up.contains("row59"), "{one_page_up}");
    assert!(
        record.lock().unwrap().written.is_empty(),
        "kept by the panel"
    );
    press(&mut terminal, KeyCode::Char('x'), KeyModifiers::NONE);
    assert!(text(&mut terminal, 20, 5).contains("row59"));
}

#[test]
fn a_plain_page_up_belongs_to_the_program() {
    let (mut terminal, record) = opened();
    press(&mut terminal, KeyCode::PageUp, KeyModifiers::NONE);
    assert_eq!(record.lock().unwrap().written, b"\x1b[5~");
}

#[test]
fn when_the_program_ends_its_session_is_released_and_the_panel_says_so() {
    let (mut terminal, record) = opened();
    output(&mut terminal, 1, Kind::Ended);
    assert_eq!(record.lock().unwrap().dropped, 1, "the session is released");
    assert!(text(&mut terminal, 60, 2).contains("ended"));
}

#[test]
fn an_ended_program_still_lets_the_user_leave_with_the_leader() {
    let (mut terminal, _) = opened();
    output(&mut terminal, 1, Kind::Ended);
    assert!(terminal.captures_text());
    press(&mut terminal, KeyCode::Char('b'), KeyModifiers::CONTROL);
    press(&mut terminal, KeyCode::Char('h'), KeyModifiers::NONE);
    assert!(terminal.take_focus_release());
}

#[test]
fn enter_or_r_restarts_a_finished_program_at_the_last_size() {
    let (mut terminal, record) = opened();
    text(&mut terminal, 30, 10);
    output(&mut terminal, 1, Kind::Ended);
    press(&mut terminal, KeyCode::Char('r'), KeyModifiers::NONE);
    assert_eq!(
        record.lock().unwrap().spawns.last(),
        Some(&Size::clamped(10, 30))
    );
    press(&mut terminal, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(record.lock().unwrap().spawns.len(), 2, "already running");
}

#[test]
fn the_end_of_an_old_run_does_not_end_the_new_one() {
    let (mut terminal, record) = opened();
    output(&mut terminal, 1, Kind::Ended);
    press(&mut terminal, KeyCode::Enter, KeyModifiers::NONE);
    output(&mut terminal, 1, Kind::Ended);
    output(&mut terminal, 1, Kind::Output(b"stale".to_vec()));
    assert!(!text(&mut terminal, 20, 3).contains("stale"));
    press(&mut terminal, KeyCode::Char('a'), KeyModifiers::NONE);
    assert_eq!(record.lock().unwrap().written, b"a", "the new run is alive");
}

#[test]
fn a_program_that_cannot_start_says_why_and_can_be_retried() {
    let (mut terminal, record) = terminal(false);
    assert!(terminal.on_open().is_empty());
    assert!(text(&mut terminal, 60, 2).contains("no shell"));
    press(&mut terminal, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(record.lock().unwrap().spawns.len(), 2);
}

#[test]
fn messages_of_other_types_are_ignored() {
    let (mut terminal, _) = opened();
    terminal.apply(Box::new(7_u32));
    assert!(terminal.captures_text());
}

#[test]
fn the_panel_lists_its_keys_and_its_help_names_the_leader() {
    let (terminal, _) = opened();
    assert!(terminal.shortcuts().len() >= 2);
    assert!(terminal.help().contains("Ctrl+B"));
}
