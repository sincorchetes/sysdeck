use ratatui::{Terminal, backend::TestBackend};

use super::*;

/// A panel that overrides nothing but what the trait requires.
struct Bare;

impl PanelView for Bare {
    fn id(&self) -> &'static str {
        "bare"
    }

    fn title(&self) -> Cow<'static, str> {
        Cow::Borrowed("Bare")
    }

    fn icon(&self) -> &'static str {
        "*"
    }

    fn draw(&mut self, _frame: &mut Frame, _area: Rect) {}
}

#[test]
fn the_default_help_names_the_basic_keys() {
    let help = Bare.help();
    for key in ["j/k", "h: back", "q: quit"] {
        assert!(help.contains(key), "{key:?} missing in {help:?}");
    }
}

#[test]
fn by_default_a_panel_lists_no_shortcuts() {
    assert!(Bare.shortcuts().is_empty());
}

/// Records the plain key it gets, to see where a key event ends up.
#[derive(Default)]
struct Recorder(Vec<KeyCode>);

impl PanelView for Recorder {
    fn id(&self) -> &'static str {
        "recorder"
    }

    fn title(&self) -> Cow<'static, str> {
        Cow::Borrowed("Recorder")
    }

    fn icon(&self) -> &'static str {
        "*"
    }

    fn handle_key(&mut self, code: KeyCode, _focus: Focus) -> Vec<Job> {
        self.0.push(code);
        vec![]
    }

    fn draw(&mut self, _frame: &mut Frame, _area: Rect) {}
}

#[test]
fn by_default_a_key_event_reaches_handle_key_without_its_modifiers() {
    use crossterm::event::KeyModifiers;

    let mut panel = Recorder::default();
    let key = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    panel.handle_key_event(key, Focus::Work);
    assert_eq!(panel.0, [KeyCode::Char('c')]);
}

#[test]
fn by_default_a_panel_starts_no_work_and_ignores_keys_and_messages() {
    let mut bare = Bare;
    assert!(bare.on_start().is_empty());
    assert!(bare.on_open().is_empty());
    assert!(!bare.captures_text());
    assert!(!bare.take_focus_release());
    assert!(!bare.wants_mouse());
    assert_eq!(bare.take_clipboard(), None);
    assert_eq!(bare.take_log_unit(), None);
    assert!(bare.open_unit_log("a.service").is_none());
    assert_eq!(bare.take_reveal(), None);
    assert!(bare.reveal(Path::new("/a")).is_none());
    let click = MouseEvent {
        kind: crossterm::event::MouseEventKind::Moved,
        column: 0,
        row: 0,
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    assert!(bare.handle_mouse(click).is_empty());
    assert!(bare.handle_key(KeyCode::Char('r'), Focus::Work).is_empty());
    bare.apply(Box::new(1_u8));
    let mut term = Terminal::new(TestBackend::new(4, 2)).unwrap();
    term.draw(|f| bare.draw(f, f.area())).unwrap();
}
