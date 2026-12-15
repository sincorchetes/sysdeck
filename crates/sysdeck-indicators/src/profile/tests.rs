use sysdeck_core::power_profile::Profile;

use super::*;

fn view(active: &str, system_active: Option<Profile>) -> View {
    View {
        active: active.to_owned(),
        system_active,
        degraded: false,
        profiles: vec![],
        system: vec![],
        savings: vec![],
        charge: vec![],
    }
}

#[test]
fn the_profile_of_the_daemon_is_what_the_icon_shows() {
    for (name, mode) in [
        ("power-saver", Mode::Saver),
        ("balanced", Mode::Balanced),
        ("performance", Mode::Performance),
    ] {
        assert_eq!(
            state_of(Some(view(name, Some(Profile::PowerSave)))),
            Some(State::Profile(mode)),
            "{name}"
        );
    }
}

#[test]
fn a_profile_with_a_name_of_its_own_shows_the_system_profile_in_use_or_balanced() {
    assert_eq!(
        state_of(Some(view("gaming", Some(Profile::FullPerformance)))),
        Some(State::Profile(Mode::Performance))
    );
    assert_eq!(
        state_of(Some(view("gaming", Some(Profile::PowerSave)))),
        Some(State::Profile(Mode::Saver))
    );
    assert_eq!(
        state_of(Some(view("gaming", None))),
        Some(State::Profile(Mode::Balanced))
    );
}

#[test]
fn without_the_daemon_there_is_no_icon() {
    assert_eq!(state_of(None), None);
}

#[test]
fn each_mode_has_a_glyph_of_its_own() {
    let glyphs: Vec<char> = [Mode::Saver, Mode::Balanced, Mode::Performance]
        .map(|mode| State::Profile(mode).icon().glyph)
        .to_vec();
    assert_eq!(glyphs.len(), 3);
    assert!(glyphs[0] != glyphs[1] && glyphs[1] != glyphs[2] && glyphs[0] != glyphs[2]);
}
