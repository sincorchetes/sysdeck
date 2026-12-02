//! The key that gives a SIM its PIN.

use super::{
    tests::{modem, press, ready, sent, typed},
    *,
};
use crate::model::{LinkState, Pin};

fn locked() -> MobilePanel {
    ready(
        vec![modem("m0", LinkState::Disconnected, Lock::Pin)],
        vec![],
    )
}

#[test]
fn u_opens_the_box_for_a_sim_that_wants_its_pin_and_it_takes_every_key() {
    let mut panel = locked();
    press(&mut panel, &[KeyCode::Char('u')]);
    assert!(panel.pin_form.is_some() && panel.captures_text());
    typed(&mut panel, "jk");
    assert!(
        panel.pin_form.is_some(),
        "the keys went to the box, not the list"
    );
    press(&mut panel, &[KeyCode::Esc]);
    assert!(panel.pin_form.is_none() && sent(&mut panel).is_empty());
}

#[test]
fn a_typed_pin_goes_to_the_sim_of_that_modem() {
    let mut panel = locked();
    press(&mut panel, &[KeyCode::Char('u')]);
    typed(&mut panel, "1234");
    press(&mut panel, &[KeyCode::Enter]);
    assert!(panel.pin_form.is_none());
    let unlock = Command::Unlock {
        sim: "/org/freedesktop/ModemManager1/SIM/m0".into(),
        pin: Pin::new("1234").unwrap(),
    };
    assert_eq!(sent(&mut panel), [unlock]);
}

#[test]
fn a_pin_that_is_not_four_to_eight_digits_is_not_sent() {
    let mut panel = locked();
    press(&mut panel, &[KeyCode::Char('u')]);
    typed(&mut panel, "12a");
    press(&mut panel, &[KeyCode::Enter]);
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.is_some());
}

#[test]
fn a_sim_that_is_ready_wants_the_puk_or_is_unknown_says_so_and_opens_nothing() {
    for lock in [Lock::None, Lock::Puk, Lock::Unknown, Lock::Other] {
        let mut panel = ready(vec![modem("m0", LinkState::Disconnected, lock)], vec![]);
        press(&mut panel, &[KeyCode::Char('u')]);
        assert!(
            panel.pin_form.is_none() && panel.notice.is_some(),
            "{lock:?}"
        );
    }
    let mut no_sim = modem("m0", LinkState::Disconnected, Lock::Pin);
    no_sim.sim = None;
    let mut panel = ready(vec![no_sim], vec![]);
    press(&mut panel, &[KeyCode::Char('u')]);
    assert!(panel.pin_form.is_none() && panel.notice.is_some());
}
