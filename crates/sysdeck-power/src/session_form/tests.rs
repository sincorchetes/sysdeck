use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::job::Message;

fn machine() -> PowerPanel {
    PowerPanel::new()
}

fn session(chosen: SessionPower) -> Session {
    Session {
        chosen,
        possible: vec![Action::Suspend, Action::PowerOff],
        laptop: false,
    }
}

fn press(panel: &mut PowerPanel, codes: &[KeyCode]) {
    for code in codes {
        panel.handle_key(*code, Focus::Work);
    }
}

fn sent(panel: &mut PowerPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

#[test]
fn i_asks_for_the_choices_and_the_form_opens_when_they_arrive() {
    let mut panel = machine();

    press(&mut panel, &[KeyCode::Char('i')]);
    assert_eq!(sent(&mut panel), [Command::ReadSession]);
    assert!(!panel.captures_text());
    panel.apply(Box::new(Message::Session(session(SessionPower::default()))));

    assert!(panel.captures_text());
}

#[test]
fn a_desktop_is_offered_idleness_only_and_a_laptop_the_lid_and_battery_too() {
    assert_eq!(fields(false).len(), 4);
    assert_eq!(fields(true).len(), 11);
}

#[test]
fn what_is_typed_is_saved_after_a_yes() {
    let mut panel = machine();
    panel.open_session_form(session(SessionPower::default()));

    press(
        &mut panel,
        &[
            KeyCode::Char('2'),
            KeyCode::Down,
            KeyCode::Char('5'),
            KeyCode::Down,
            KeyCode::Right,
            KeyCode::Down,
            KeyCode::Char('3'),
            KeyCode::Char('0'),
            KeyCode::Enter,
            KeyCode::Char('y'),
        ],
    );

    let mut expected = SessionPower::default();
    expected.mains.dim_minutes = Some(2);
    expected.mains.lock_minutes = Some(5);
    expected.mains.idle = Some("suspend".to_owned());
    expected.mains.idle_minutes = Some(30);
    assert_eq!(sent(&mut panel), [Command::SaveSession(expected)]);
}

#[test]
fn an_idle_action_with_no_time_or_an_impossible_one_is_refused() {
    for typed in ["", "0", "9999"] {
        let mut panel = machine();
        panel.open_session_form(session(SessionPower::default()));
        press(
            &mut panel,
            &[KeyCode::Down, KeyCode::Down, KeyCode::Right, KeyCode::Down],
        );
        for c in typed.chars() {
            press(&mut panel, &[KeyCode::Char(c)]);
        }

        press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);

        assert!(sent(&mut panel).is_empty(), "{typed:?}");
        assert!(panel.captures_text(), "{typed:?}");
    }
}

#[test]
fn dimming_takes_zero_as_never_and_refuses_what_is_too_long() {
    for (typed, saved) in [("0", Some(0)), ("", None), ("9999", None)] {
        let mut panel = machine();
        panel.open_session_form(session(SessionPower::default()));
        for c in typed.chars() {
            press(&mut panel, &[KeyCode::Char(c)]);
        }
        press(&mut panel, &[KeyCode::Enter, KeyCode::Char('y')]);

        let mut expected = SessionPower::default();
        expected.mains.dim_minutes = saved;
        let refused = typed == "9999";
        let want = if refused {
            vec![]
        } else {
            vec![Command::SaveSession(expected)]
        };
        assert_eq!(sent(&mut panel), want, "{typed:?}");
    }
}

#[test]
fn only_what_the_machine_can_do_is_offered_but_what_was_chosen_stays() {
    let mut chosen = SessionPower::default();
    chosen.mains.idle = Some("hibernate".to_owned());
    let session = session(chosen);

    assert_eq!(
        offers(Field::Idle(Supply::Mains), &session),
        [Action::Suspend, Action::Hibernate, Action::PowerOff]
    );
    assert_eq!(
        offers(Field::Lid(Supply::Mains), &session),
        [Action::Nothing, Action::Suspend, Action::PowerOff]
    );
}

#[test]
fn what_a_desktop_does_not_show_is_kept() {
    let mut chosen = SessionPower {
        low_battery: Some("suspend".to_owned()),
        ..SessionPower::default()
    };
    chosen.battery.lid = Some("nothing".to_owned());

    let form = SessionForm::new(session(chosen.clone()), false);

    assert_eq!(form.read(), Ok(chosen));
}

#[test]
fn a_laptop_form_left_as_it_was_reads_back_the_same() {
    let mut chosen = SessionPower {
        low_battery: Some("power-off".to_owned()),
        ..SessionPower::default()
    };
    chosen.mains.lid = Some("nothing".to_owned());
    chosen.battery.lid = Some("suspend".to_owned());
    chosen.battery.lock_minutes = Some(2);

    let form = SessionForm::new(session(chosen.clone()), true);

    assert_eq!(form.read(), Ok(chosen));
}

#[test]
fn a_laptop_gets_its_rows_even_with_no_reading_of_the_power_daemon() {
    let mut panel = machine();
    panel.open_session_form(Session {
        laptop: true,
        ..session(SessionPower::default())
    });
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();

    term.draw(|f| panel.draw(f, f.area())).unwrap();

    let screen = term.backend().to_string();
    assert!(
        screen.contains("Battery") && screen.contains("lid closed"),
        "{screen}"
    );
}
