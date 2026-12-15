use super::*;

fn icon(state: State) -> (char, Tone) {
    let icon = state.icon();
    (icon.glyph, icon.tone)
}

#[test]
fn what_is_off_or_idle_is_muted_and_what_is_in_use_is_not() {
    assert_eq!(icon(State::Wifi(Wifi::Off)).1, Tone::Muted);
    assert_eq!(icon(State::Wifi(Wifi::Disconnected)).1, Tone::Muted);
    assert_eq!(icon(State::Wifi(Wifi::Connected)).1, Tone::Text);
    assert_eq!(icon(State::Ethernet(Ethernet::Unplugged)).1, Tone::Muted);
    assert_eq!(icon(State::Ethernet(Ethernet::Connected)).1, Tone::Text);
    assert_eq!(icon(State::Vpn(Vpn::Down)).1, Tone::Muted);
    assert_eq!(icon(State::Vpn(Vpn::Up)).1, Tone::Text);
}

#[test]
fn bluetooth_has_three_looks_and_recording_is_the_color_of_trouble() {
    let tones = [Bluetooth::Off, Bluetooth::On, Bluetooth::Connected]
        .map(|state| icon(State::Bluetooth(state)).1);
    assert_eq!(tones, [Tone::Muted, Tone::Text, Tone::Accent]);
    assert_eq!(
        icon(State::Record(Record::Idle)),
        (glyph::RECORD, Tone::Muted)
    );
    assert_eq!(
        icon(State::Record(Record::Recording)),
        (glyph::RECORD, Tone::Bad)
    );
}

#[test]
fn a_muted_sound_has_its_own_glyph_whatever_the_level() {
    assert_eq!(
        icon(State::Sound(Sound::Muted)),
        (glyph::VOLUME_OFF, Tone::Muted)
    );
    for level in [0, 40, 100] {
        assert_eq!(
            icon(State::Sound(Sound::Level(level))),
            (glyph::VOLUME, Tone::Text)
        );
    }
}

#[test]
fn each_indicator_has_a_glyph_of_its_own() {
    let glyphs = [
        State::Wifi(Wifi::Connected),
        State::Ethernet(Ethernet::Connected),
        State::Vpn(Vpn::Up),
        State::Bluetooth(Bluetooth::On),
        State::Sound(Sound::Level(1)),
        State::Record(Record::Idle),
    ]
    .map(|state| state.icon().glyph);
    let mut unique = glyphs.to_vec();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), glyphs.len());
}

#[test]
fn a_state_knows_its_indicator() {
    use sysdeck_core::bar_indicators::Indicator;
    assert_eq!(State::Wifi(Wifi::Off).indicator(), Indicator::Wifi);
    assert_eq!(
        State::Ethernet(Ethernet::Unplugged).indicator(),
        Indicator::Ethernet
    );
    assert_eq!(State::Vpn(Vpn::Up).indicator(), Indicator::Vpn);
    assert_eq!(
        State::Bluetooth(Bluetooth::On).indicator(),
        Indicator::Bluetooth
    );
    assert_eq!(State::Sound(Sound::Muted).indicator(), Indicator::Sound);
    assert_eq!(State::Record(Record::Idle).indicator(), Indicator::Record);
}
