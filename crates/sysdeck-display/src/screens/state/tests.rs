use super::*;
use crate::screens::testing::{TempDir, compositor_with_one_monitor, desk_screen};

fn panel_with_one_screen() -> (Screens, mpsc::Receiver<Command>) {
    let home = TempDir::new();
    let (compositor, _) = compositor_with_one_monitor(&home);
    let mut screens = Screens::new(Some(Arc::new(compositor)));
    let (_, commands) = screens.waiting.take().unwrap();
    screens.apply(Message::Screens(vec![desk_screen()]));
    (screens, commands)
}

#[test]
fn a_change_is_asked_only_after_a_yes() {
    let (mut screens, mut commands) = panel_with_one_screen();
    screens.open(0);
    screens.key(KeyCode::Enter);
    assert!(commands.try_recv().is_err());
    screens.key(KeyCode::Char('y'));
    let expected = Command::Try {
        name: "DP-1".into(),
        settings: desk_screen().now,
    };
    assert_eq!(commands.try_recv(), Ok(expected));
    assert!(!screens.is_busy());
}

#[test]
fn a_trial_takes_the_keys_until_it_is_answered() {
    let (mut screens, mut commands) = panel_with_one_screen();
    screens.apply(Message::Trial(15));
    assert!(screens.is_busy());
    screens.key(KeyCode::Char('j'));
    screens.key(KeyCode::Char('y'));
    assert_eq!(commands.try_recv(), Ok(Command::Keep));
    screens.key(KeyCode::Esc);
    assert_eq!(commands.try_recv(), Ok(Command::Undo));
    screens.apply(Message::PutBack);
    assert!(!screens.is_busy());
}

#[test]
fn turning_off_the_only_monitor_is_refused_in_the_form() {
    let (mut screens, mut commands) = panel_with_one_screen();
    screens.open(0);
    screens.key(KeyCode::Char(' '));
    screens.key(KeyCode::Enter);
    screens.key(KeyCode::Char('y'));
    assert!(commands.try_recv().is_err());
    assert!(screens.is_busy());
}
