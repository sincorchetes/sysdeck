use super::*;
use crate::signals::Target;

fn menu() -> SignalMenu {
    SignalMenu::new(Target {
        pid: 42,
        start_ticks: 9000,
        name: "sshd".into(),
    })
}

fn press(menu: &mut SignalMenu, codes: &[KeyCode]) -> Key<Signal> {
    let mut last = Key::Nothing;
    for code in codes {
        last = menu.handle_key(*code);
    }
    last
}

#[test]
fn it_starts_on_the_polite_signal_and_waits_for_a_choice() {
    let menu = menu();
    assert_eq!(menu.highlighted(), Signal::Term);
    assert_eq!(menu.step, Step::Choosing);
}

#[test]
fn the_arrows_and_j_k_move_through_the_signals_and_stop_at_both_ends() {
    let mut menu = menu();
    press(&mut menu, &[KeyCode::Down, KeyCode::Char('j')]);
    assert_eq!(menu.highlighted(), Signal::ALL[2]);
    press(&mut menu, &[KeyCode::Up, KeyCode::Char('k')]);
    assert_eq!(menu.highlighted(), Signal::Term);
    press(&mut menu, &[KeyCode::Up]);
    assert_eq!(menu.selected, 0);
    press(&mut menu, &[KeyCode::Down; 20]);
    assert_eq!(menu.selected, Signal::ALL.len() - 1);
}

#[test]
fn choosing_a_signal_asks_to_confirm_it() {
    let mut menu = menu();
    press(&mut menu, &[KeyCode::Down]); // SIGKILL
    assert_eq!(menu.handle_key(KeyCode::Enter), Key::Nothing);
    assert_eq!(menu.step, Step::Confirming(Signal::Kill));
}

#[test]
fn yes_or_enter_sends_what_was_confirmed() {
    for yes in [KeyCode::Char('y'), KeyCode::Enter] {
        let mut menu = menu();
        press(&mut menu, &[KeyCode::Down, KeyCode::Enter]);
        assert_eq!(menu.handle_key(yes), Key::Send(Signal::Kill), "{yes:?}");
    }
}

#[test]
fn no_or_escape_goes_back_to_the_list_with_the_same_signal() {
    for no in [KeyCode::Char('n'), KeyCode::Esc] {
        let mut menu = menu();
        press(&mut menu, &[KeyCode::Down, KeyCode::Enter]);
        assert_eq!(menu.handle_key(no), Key::Nothing, "{no:?}");
        assert_eq!(menu.step, Step::Choosing);
        assert_eq!(menu.highlighted(), Signal::Kill);
    }
}

#[test]
fn any_other_key_while_confirming_changes_nothing() {
    let mut menu = menu();
    press(&mut menu, &[KeyCode::Enter]);
    for code in [KeyCode::Char('x'), KeyCode::Down, KeyCode::Tab] {
        assert_eq!(menu.handle_key(code), Key::Nothing, "{code:?}");
        assert_eq!(menu.step, Step::Confirming(Signal::Term));
    }
}

#[test]
fn resuming_is_sent_without_asking() {
    let mut menu = menu();
    press(&mut menu, &[KeyCode::Down; 6]); // SIGCONT
    assert_eq!(menu.highlighted(), Signal::Cont);
    assert_eq!(menu.handle_key(KeyCode::Enter), Key::Send(Signal::Cont));
}

#[test]
fn the_back_keys_close_the_list_but_not_the_question() {
    for back in [
        KeyCode::Esc,
        KeyCode::Left,
        KeyCode::Char('q'),
        KeyCode::Char('h'),
    ] {
        assert_eq!(menu().handle_key(back), Key::Close, "{back:?}");
    }
    let mut asking = menu();
    press(&mut asking, &[KeyCode::Enter]);
    assert_eq!(asking.handle_key(KeyCode::Char('q')), Key::Nothing);
}

#[test]
fn other_keys_in_the_list_do_nothing() {
    let mut menu = menu();
    assert_eq!(menu.handle_key(KeyCode::Char('x')), Key::Nothing);
    assert_eq!((menu.selected, menu.step), (0, Step::Choosing));
}
