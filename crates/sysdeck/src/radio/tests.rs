#![allow(clippy::unwrap_used)]

use std::sync::Mutex;

use super::*;

/// Radios that keep their state, log what they were told to switch, and may refuse to come on
/// (a switch of the hardware).
struct Fake {
    state: Mutex<Radios>,
    told: Mutex<Vec<Radios>>,
    wifi_stuck_off: bool,
}

impl Fake {
    fn new(wifi: Option<bool>, bluetooth: Option<bool>) -> Self {
        Self {
            state: Mutex::new(radios(wifi, bluetooth)),
            told: Mutex::default(),
            wifi_stuck_off: false,
        }
    }
}

impl Backend for Fake {
    fn read(&self) -> BoxFuture<'_, Radios> {
        Box::pin(async { *self.state.lock().unwrap() })
    }

    fn set(&self, want: Radios, now: Radios) -> BoxFuture<'_, Radios> {
        Box::pin(async move {
            self.told.lock().unwrap().push(want);
            let mut state = self.state.lock().unwrap();
            if let Some(on) = want.wifi {
                state.wifi = Some(on && !self.wifi_stuck_off);
            }
            if let Some(on) = want.bluetooth {
                state.bluetooth = Some(on);
            }
            Radios {
                wifi: want.wifi.and(state.wifi).or(now.wifi),
                bluetooth: want.bluetooth.and(state.bluetooth).or(now.bluetooth),
            }
        })
    }
}

#[tokio::test]
async fn a_press_switches_what_the_plan_says_and_tells_what_was_left() {
    let fake = Fake::new(ON, ON);

    let said = press_on(&fake, Radio::Wifi).await;

    assert_eq!(said, Some(Changed::Wifi(false)));
    assert_eq!(*fake.told.lock().unwrap(), [radios(OFF, NONE)]);
    assert_eq!(*fake.state.lock().unwrap(), radios(OFF, ON));
}

#[tokio::test]
async fn the_airplane_press_goes_through_every_radio_there_is() {
    let fake = Fake::new(ON, OFF);
    assert_eq!(
        press_on(&fake, Radio::Airplane).await,
        Some(Changed::Airplane(true))
    );
    assert_eq!(*fake.state.lock().unwrap(), radios(OFF, OFF));
    assert_eq!(
        press_on(&fake, Radio::Airplane).await,
        Some(Changed::Airplane(false))
    );
    assert_eq!(*fake.state.lock().unwrap(), radios(ON, ON));
}

#[tokio::test]
async fn what_is_said_is_what_the_radio_is_and_not_what_was_asked() {
    let mut fake = Fake::new(OFF, NONE);
    fake.wifi_stuck_off = true;

    // Asked to come on, it stays off, and so the notice says; so does the airplane mode.
    assert_eq!(
        press_on(&fake, Radio::Wifi).await,
        Some(Changed::Wifi(false))
    );
    assert_eq!(
        press_on(&fake, Radio::Airplane).await,
        Some(Changed::Airplane(true))
    );
}

#[tokio::test]
async fn with_no_radio_the_key_is_about_nothing_is_switched_or_said() {
    let fake = Fake::new(NONE, ON);

    assert_eq!(press_on(&fake, Radio::Wifi).await, None);
    assert_eq!(*fake.told.lock().unwrap(), [radios(NONE, NONE)]);
    assert_eq!(*fake.state.lock().unwrap(), radios(NONE, ON));
}

#[test]
fn a_radio_that_could_not_be_asked_is_worth_nothing() {
    assert_eq!(report("x", Ok::<_, String>(true)), Some(true));
    assert_eq!(report::<bool>("x", Err("no bus".to_owned())), None);
}

const fn radios(wifi: Option<bool>, bluetooth: Option<bool>) -> Radios {
    Radios { wifi, bluetooth }
}

const ON: Option<bool> = Some(true);
const OFF: Option<bool> = Some(false);
const NONE: Option<bool> = None;

#[test]
fn each_word_of_a_key_is_one_radio_and_nothing_else_is() {
    assert_eq!(Radio::parse("wifi"), Some(Radio::Wifi));
    assert_eq!(Radio::parse("bluetooth"), Some(Radio::Bluetooth));
    assert_eq!(Radio::parse("airplane"), Some(Radio::Airplane));
    for other in ["", "Wifi", "wlan", "rfkill", "wifi ", "../wifi"] {
        assert_eq!(Radio::parse(other), None, "{other:?}");
    }
}

#[test]
fn a_radio_key_changes_its_radio_and_leaves_the_other_alone() {
    let both_on = radios(ON, ON);
    assert_eq!(plan(Radio::Wifi, both_on), radios(OFF, NONE));
    assert_eq!(plan(Radio::Bluetooth, both_on), radios(NONE, OFF));
    let both_off = radios(OFF, OFF);
    assert_eq!(plan(Radio::Wifi, both_off), radios(ON, NONE));
    assert_eq!(plan(Radio::Bluetooth, both_off), radios(NONE, ON));
}

#[test]
fn a_radio_the_machine_does_not_have_is_not_touched() {
    assert_eq!(plan(Radio::Wifi, radios(NONE, ON)), radios(NONE, NONE));
    assert_eq!(plan(Radio::Bluetooth, radios(ON, NONE)), radios(NONE, NONE));
}

#[test]
fn the_airplane_key_turns_everything_off_if_anything_is_on_and_everything_on_if_nothing_is() {
    let cases = [
        (radios(ON, ON), radios(OFF, OFF)),
        (radios(ON, OFF), radios(OFF, OFF)),
        (radios(OFF, ON), radios(OFF, OFF)),
        (radios(OFF, OFF), radios(ON, ON)),
    ];
    for (now, want) in cases {
        assert_eq!(plan(Radio::Airplane, now), want, "{now:?}");
    }
}

#[test]
fn the_airplane_key_leaves_alone_the_radio_that_is_not_there() {
    assert_eq!(plan(Radio::Airplane, radios(ON, NONE)), radios(OFF, NONE));
    assert_eq!(plan(Radio::Airplane, radios(NONE, OFF)), radios(NONE, ON));
    assert_eq!(
        plan(Radio::Airplane, radios(NONE, NONE)),
        radios(NONE, NONE)
    );
}

#[test]
fn what_is_told_is_what_the_radios_are_and_not_what_was_asked() {
    assert_eq!(
        told(Radio::Wifi, radios(OFF, ON)),
        Some(Changed::Wifi(false))
    );
    assert_eq!(
        told(Radio::Wifi, radios(ON, NONE)),
        Some(Changed::Wifi(true))
    );
    assert_eq!(
        told(Radio::Bluetooth, radios(ON, OFF)),
        Some(Changed::Bluetooth(false))
    );
    assert_eq!(told(Radio::Wifi, radios(NONE, ON)), None);
    assert_eq!(told(Radio::Bluetooth, radios(ON, NONE)), None);
}

#[test]
fn the_airplane_mode_is_on_when_no_radio_is() {
    assert_eq!(
        told(Radio::Airplane, radios(OFF, OFF)),
        Some(Changed::Airplane(true))
    );
    assert_eq!(
        told(Radio::Airplane, radios(OFF, NONE)),
        Some(Changed::Airplane(true))
    );
    // A radio that did not go off keeps the mode off, whatever was asked.
    assert_eq!(
        told(Radio::Airplane, radios(OFF, ON)),
        Some(Changed::Airplane(false))
    );
    assert_eq!(told(Radio::Airplane, radios(NONE, NONE)), None);
}
