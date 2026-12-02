use crossterm::event::KeyCode;

use super::*;
use crate::OptionOutcome;

fn base() -> Behavior {
    Behavior {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
    }
}

fn form(behavior: &Behavior) -> OptionForm {
    OptionForm::new("x", behavior_rows(behavior))
}

fn press(form: &mut OptionForm, keys: &[KeyCode]) {
    for key in keys {
        assert_eq!(form.handle_key(*key), OptionOutcome::Open, "{key:?}");
    }
}

fn go_to(form: &mut OptionForm, row: usize) {
    for _ in 0..BEHAVIOR_ROWS {
        if form.focus_row() == row {
            return;
        }
        press(form, &[KeyCode::Tab]);
    }
}

#[test]
fn nothing_changed_reads_back_the_same_for_every_kind_of_value() {
    for behavior in [
        base(),
        Behavior {
            autoconnect: false,
            priority: -5,
            metered: Metered::No,
            ..base()
        },
        Behavior {
            mac: MacMode::Fixed("00:11:22:33:44:55".into()),
            ..base()
        },
        Behavior {
            mac: MacMode::Stable,
            metered: Metered::Yes,
            ..base()
        },
    ] {
        assert_eq!(
            read_behavior(&form(&behavior), &behavior.mac),
            Ok(behavior.clone())
        );
    }
}

#[test]
fn there_are_as_many_rows_as_said() {
    assert_eq!(behavior_rows(&base()).len(), BEHAVIOR_ROWS);
}

#[test]
fn what_is_typed_and_chosen_is_what_is_read() {
    let mut form = form(&base());
    press(&mut form, &[KeyCode::Char(' ')]);
    go_to(&mut form, PRIORITY_ROW);
    press(
        &mut form,
        &[KeyCode::Backspace, KeyCode::Char('-'), KeyCode::Char('3')],
    );
    go_to(&mut form, METERED);
    press(&mut form, &[KeyCode::Right]);
    go_to(&mut form, MAC_ROW);
    press(&mut form, &[KeyCode::Right, KeyCode::Right, KeyCode::Right]);
    let read = read_behavior(&form, &MacMode::Default).unwrap();
    assert_eq!(
        read,
        Behavior {
            autoconnect: false,
            priority: -3,
            metered: Metered::Yes,
            mac: MacMode::Random
        }
    );
}

#[test]
fn a_priority_that_is_not_a_number_or_out_of_range_blames_its_row() {
    for typed in ["--", "", "1000", "-1000"] {
        let mut form = form(&base());
        go_to(&mut form, PRIORITY_ROW);
        press(&mut form, &[KeyCode::Backspace]);
        for c in typed.chars() {
            press(&mut form, &[KeyCode::Char(c)]);
        }
        let error = read_behavior(&form, &MacMode::Default).unwrap_err();
        assert_eq!(error.0, PRIORITY_ROW, "{typed:?}");
    }
}

#[test]
fn a_hand_set_address_that_is_not_one_is_refused() {
    let odd = Behavior {
        mac: MacMode::Fixed("nope".into()),
        ..base()
    };
    let error = read_behavior(&form(&odd), &odd.mac).unwrap_err();
    assert_eq!(error.0, MAC_ROW);
}
