use super::*;

#[test]
fn a_volume_is_the_average_of_its_channels_in_percent() {
    assert_eq!(percent(&[NORM, NORM]), 100);
    assert_eq!(percent(&[NORM / 2, NORM / 2]), 50);
    assert_eq!(percent(&[NORM, 0]), 50);
    assert_eq!(percent(&[]), 0);
    assert_eq!(percent(&[NORM * 3 / 2]), 150);
}

#[test]
fn setting_a_level_keeps_the_balance_between_channels() {
    // The left channel is twice the right one.
    let raw = [NORM * 8 / 10, NORM * 4 / 10];
    let set = at_percent(&raw, 30);
    assert_eq!(percent(&set), 30);
    assert!(set[0].abs_diff(set[1] * 2) <= 1, "{set:?}");
}

#[test]
fn silent_channels_all_go_to_the_level_asked() {
    assert_eq!(at_percent(&[0, 0], 50), vec![NORM / 2, NORM / 2]);
}

#[test]
fn no_channel_goes_past_the_loudest_allowed() {
    let top = NORM * MAX_PERCENT / 100;
    assert!(at_percent(&[NORM, 1], 150).iter().all(|v| *v <= top));
    assert!(at_percent(&[NORM, NORM], 999).iter().all(|v| *v == top));
}

#[test]
fn a_volume_with_no_channels_still_has_one_to_send() {
    assert_eq!(at_percent(&[], 40).len(), 1);
}

#[test]
fn what_is_sent_back_must_be_a_plain_name() {
    assert!(plain("alsa_output.pci-0000_01_00.1.hdmi-stereo"));
    for bad in ["", "a\0b", "a\nb", &"x".repeat(256)] {
        assert!(!plain(bad), "{bad:?}");
    }
}

#[test]
fn text_from_the_server_is_cleaned_and_cut() {
    assert_eq!(clean("a\x1b[31mb"), "a?[31mb");
    assert_eq!(clean(&"x".repeat(500)).len(), MAX_TEXT);
}

fn card(active: Option<&str>, profiles: &[(&str, bool)]) -> Card {
    Card {
        index: 1,
        label: "Card".into(),
        profiles: profiles
            .iter()
            .map(|(name, available)| Profile {
                name: (*name).into(),
                label: (*name).into(),
                available: *available,
            })
            .collect(),
        active: active.map(str::to_owned),
    }
}

#[test]
fn the_next_profile_skips_what_is_unavailable_and_goes_round() {
    let card = card(
        Some("a"),
        &[("off", true), ("a", true), ("b", false), ("c", true)],
    );
    assert_eq!(card.next_profile().unwrap().name, "c");
    let card = card_at_end();
    assert_eq!(card.next_profile().unwrap().name, "off");
}

fn card_at_end() -> Card {
    card(Some("c"), &[("off", true), ("a", true), ("c", true)])
}

#[test]
fn a_card_with_nothing_else_to_use_offers_nothing() {
    assert!(
        card(Some("off"), &[("off", true), ("a", false)])
            .next_profile()
            .is_none()
    );
    assert!(card(None, &[]).next_profile().is_none());
}
