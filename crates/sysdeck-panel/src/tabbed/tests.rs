use std::{cell::RefCell, rc::Rc};

use ratatui::{Terminal, backend::TestBackend};

use super::*;

#[derive(Default)]
struct Log {
    keys: Vec<KeyCode>,
    opened: u32,
    messages: Vec<u32>,
}

/// A tab that records what reaches it.
struct Tab {
    id: &'static str,
    typing: bool,
    log: Rc<RefCell<Log>>,
}

impl PanelView for Tab {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> Cow<'static, str> {
        Cow::Borrowed(self.id)
    }

    fn icon(&self) -> &'static str {
        "*"
    }

    fn captures_text(&self) -> bool {
        self.typing
    }

    fn on_open(&mut self) -> Vec<Job> {
        self.log.borrow_mut().opened += 1;
        vec![]
    }

    fn handle_key(&mut self, code: KeyCode, _focus: Focus) -> Vec<Job> {
        self.log.borrow_mut().keys.push(code);
        vec![]
    }

    fn apply(&mut self, message: Message) {
        if let Ok(number) = message.downcast::<u32>() {
            self.log.borrow_mut().messages.push(*number);
        }
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        frame.render_widget(Paragraph::new(self.id), area);
    }
}

fn tabs(typing: bool) -> (Tabbed, [Rc<RefCell<Log>>; 2]) {
    let logs = [Rc::default(), Rc::default()];
    let tab = |id, log: &Rc<RefCell<Log>>| -> Box<dyn PanelView> {
        Box::new(Tab {
            id,
            typing,
            log: log.clone(),
        })
    };
    let tabbed = Tabbed::new(
        "group",
        || Cow::Borrowed("Group"),
        "G",
        vec![tab("one", &logs[0]), tab("two", &logs[1])],
    );
    (tabbed, logs)
}

fn press(tabbed: &mut Tabbed, c: char) {
    tabbed.handle_key(KeyCode::Char(c), Focus::Work);
}

#[test]
fn the_brackets_change_tab_and_wrap() {
    let (mut tabbed, _) = tabs(false);
    press(&mut tabbed, ']');
    assert_eq!(tabbed.current, 1);
    press(&mut tabbed, ']');
    assert_eq!(tabbed.current, 0);
    press(&mut tabbed, '[');
    assert_eq!(tabbed.current, 1);
}

#[test]
fn other_keys_go_to_the_tab_on_show() {
    let (mut tabbed, [one, two]) = tabs(false);
    press(&mut tabbed, 'j');
    press(&mut tabbed, ']');
    press(&mut tabbed, 'k');
    assert_eq!(one.borrow().keys, [KeyCode::Char('j')]);
    assert_eq!(two.borrow().keys, [KeyCode::Char('k')]);
}

#[test]
fn a_tab_taking_text_keeps_the_brackets() {
    let (mut tabbed, [one, _]) = tabs(true);
    press(&mut tabbed, ']');
    assert_eq!(tabbed.current, 0);
    assert_eq!(one.borrow().keys, [KeyCode::Char(']')]);
}

#[test]
fn the_brackets_are_for_the_tab_while_the_sidebar_has_the_focus() {
    let (mut tabbed, _) = tabs(false);
    tabbed.handle_key(KeyCode::Char(']'), Focus::Sidebar);
    assert_eq!(tabbed.current, 0);
}

#[test]
fn a_tab_is_opened_the_first_time_it_is_on_show_only() {
    let (mut tabbed, [one, two]) = tabs(false);
    tabbed.on_open();
    tabbed.on_open();
    press(&mut tabbed, ']');
    press(&mut tabbed, ']');
    press(&mut tabbed, ']');
    assert_eq!((one.borrow().opened, two.borrow().opened), (1, 1));
}

#[test]
fn a_message_reaches_the_tab_that_owns_its_id() {
    let (mut tabbed, [one, two]) = tabs(false);
    assert!(tabbed.owns("group") && tabbed.owns("two") && !tabbed.owns("three"));
    tabbed.apply_to("two", Box::new(7_u32));
    assert!(one.borrow().messages.is_empty());
    assert_eq!(two.borrow().messages, [7]);
}

#[test]
fn it_draws_the_bar_and_the_tab_under_it() {
    let (mut tabbed, _) = tabs(false);
    let mut terminal = Terminal::new(TestBackend::new(20, 3)).unwrap();
    terminal.draw(|f| tabbed.draw(f, f.area())).unwrap();
    let rows: Vec<String> = (0..2)
        .map(|y| {
            (0..20)
                .map(|x| terminal.backend().buffer()[(x, y)].symbol().to_owned())
                .collect()
        })
        .collect();
    assert!(rows[0].contains("one") && rows[0].contains("two"));
    assert!(rows[1].starts_with("one"));
}

#[test]
fn the_help_lists_the_keys_to_change_tab() {
    let (tabbed, _) = tabs(false);
    assert!(
        tabbed
            .shortcuts()
            .iter()
            .any(|g| g.shortcuts.iter().any(|s| s.keys == "[ ]"))
    );
}

#[test]
fn without_tabs_it_does_nothing_and_does_not_crash() {
    let mut tabbed = Tabbed::new("empty", || Cow::Borrowed("Empty"), "E", vec![]);
    press(&mut tabbed, ']');
    assert!(tabbed.on_open().is_empty());
    let mut terminal = Terminal::new(TestBackend::new(10, 3)).unwrap();
    terminal.draw(|f| tabbed.draw(f, f.area())).unwrap();
}

fn click(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

fn drawn(tabbed: &mut Tabbed) {
    let mut terminal = Terminal::new(TestBackend::new(30, 3)).unwrap();
    terminal.draw(|f| tabbed.draw(f, f.area())).unwrap();
}

#[test]
fn a_click_on_a_label_of_the_bar_shows_that_tab_and_opens_it() {
    let (mut tabbed, logs) = tabs(false);
    drawn(&mut tabbed);
    assert!(tabbed.wants_mouse());
    tabbed.handle_mouse(click(7, 0));
    assert_eq!((tabbed.current, logs[1].borrow().opened), (1, 1));
    tabbed.handle_mouse(click(2, 0));
    assert_eq!(tabbed.current, 0);
}

#[test]
fn a_click_off_the_labels_or_below_the_bar_changes_nothing() {
    let (mut tabbed, _) = tabs(false);
    drawn(&mut tabbed);
    for (column, row) in [(0, 0), (11, 0), (25, 0), (7, 1)] {
        tabbed.handle_mouse(click(column, row));
        assert_eq!(tabbed.current, 0, "{column},{row}");
    }
}
