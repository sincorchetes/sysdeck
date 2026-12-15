use sysdeck_core::bar_tray::TrayPosition;
use sysdeck_indicators::{Fake, Sound, Tone, Wifi};

use super::*;

/// Every indicator says something, and the sources made are counted.
fn indicators() -> Indicators {
    Indicators::with(Box::new(|indicator| {
        let state = match indicator {
            Indicator::Wifi => State::Wifi(Wifi::Connected),
            _ => State::Sound(Sound::Muted),
        };
        Some(Box::new(Fake::new(indicator, Some(state))))
    }))
}

fn without(indicator: Indicator) -> BarIndicators {
    let mut choice = BarIndicators::default();
    choice.set(indicator, false);
    choice
}

#[test]
fn nothing_is_loaded_until_the_first_choice_even_if_it_is_the_default() {
    let mut indicators = indicators();
    assert!(indicators.icons().is_empty());
    assert!(indicators.choose(BarIndicators::default()));
    assert_eq!(indicators.icons().len(), Indicator::ALL.len());
}

#[test]
fn the_same_choice_again_is_no_change() {
    let mut indicators = indicators();
    indicators.choose(without(Indicator::Wifi));
    assert!(!indicators.choose(without(Indicator::Wifi)));
}

#[test]
fn one_that_is_turned_off_is_not_shown_and_comes_back_when_turned_on() {
    let mut indicators = indicators();
    indicators.choose(BarIndicators::default());
    assert!(indicators.choose(without(Indicator::Wifi)));
    assert_eq!(indicators.icons().len(), Indicator::ALL.len() - 1);
    assert!(indicators.choose(BarIndicators::default()));
    assert_eq!(indicators.icons().len(), Indicator::ALL.len());
}

#[test]
fn the_icons_have_the_role_of_their_state() {
    let mut indicators = indicators();
    indicators.choose(without(Indicator::Record));
    let tones: Vec<Tone> = indicators.icons().iter().map(|icon| icon.tone).collect();
    assert!(tones.contains(&Tone::Text), "the Wi-Fi that is connected");
    assert!(tones.contains(&Tone::Muted), "a sound that is muted");
}

#[test]
fn the_place_is_the_one_chosen_and_the_right_before_any() {
    let mut indicators = indicators();
    assert_eq!(indicators.place(), TrayPosition::Right);
    indicators.choose(BarIndicators {
        place: Some("left".to_owned()),
        ..BarIndicators::default()
    });
    assert_eq!(indicators.place(), TrayPosition::Left);
}

#[test]
fn an_indicator_is_found_by_its_place_among_the_ones_drawn_and_a_missing_one_is_not() {
    let mut indicators = indicators();
    assert_eq!(
        indicators.find(Indicator::Wifi),
        None,
        "nothing is loaded yet"
    );
    indicators.choose(without(Indicator::Vpn));
    let (at, state) = indicators.find(Indicator::Wifi).unwrap();
    assert_eq!(state, State::Wifi(Wifi::Connected));
    assert_eq!(indicators.nth(at), Some(state));
    assert_eq!(indicators.find(Indicator::Vpn), None, "turned off");
}

#[test]
fn only_the_wifi_menu_scans_as_it_opens() {
    for which in Indicator::ALL {
        assert_eq!(scans_on_open(which), which == Indicator::Wifi);
    }
}
