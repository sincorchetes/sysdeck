use super::*;

fn chosen(profile: Option<&str>, ascii: Option<bool>) -> Config {
    Config {
        profile: profile.map(str::to_owned),
        ascii_icons: ascii,
        ..Config::default()
    }
}

#[test]
fn with_nothing_chosen_a_console_gets_16_colors_and_letters_and_a_terminal_the_default() {
    let nothing = chosen(None, None);
    assert_eq!(profile_for(&nothing, true), Profile::Basic16);
    assert!(ascii_icons_for(&nothing, true));
    assert_eq!(profile_for(&nothing, false), Profile::Mocha);
    assert!(!ascii_icons_for(&nothing, false));
}

#[test]
fn what_the_user_chose_wins_over_the_terminal() {
    let config = chosen(Some("latte"), Some(false));
    assert_eq!(profile_for(&config, true), Profile::Latte);
    assert!(!ascii_icons_for(&config, true));
    assert!(ascii_icons_for(&chosen(None, Some(true)), false));
}

#[test]
fn a_profile_that_is_not_known_is_as_if_nothing_was_chosen() {
    assert_eq!(
        profile_for(&chosen(Some("neon"), None), false),
        Profile::Mocha
    );
    assert_eq!(
        profile_for(&chosen(Some("neon"), None), true),
        Profile::Basic16
    );
}
