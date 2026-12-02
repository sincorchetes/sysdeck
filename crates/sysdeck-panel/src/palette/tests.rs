use super::*;

#[test]
fn the_default_profile_is_mocha() {
    assert_eq!(Profile::default(), Profile::Mocha);
    assert_eq!(Profile::Mocha.colors().base, Color::Rgb(30, 30, 46));
}

#[test]
fn every_profile_has_its_own_key_that_reads_back() {
    for profile in Profile::ALL {
        assert_eq!(Profile::from_key(profile.key()), Some(profile));
    }
    assert_eq!(Profile::from_key("neon"), None);
}

#[test]
fn no_two_profiles_share_their_base_and_text_colors() {
    for (a, b) in [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)] {
        let (a, b) = (Profile::ALL[a].colors(), Profile::ALL[b].colors());
        assert!(a.base != b.base || a.text != b.text);
    }
}

#[test]
fn text_is_never_the_color_of_the_background_in_any_profile() {
    for profile in Profile::ALL {
        let colors = profile.colors();
        assert_ne!(colors.text, colors.base, "{profile:?}");
        assert_ne!(colors.text, colors.surface, "{profile:?}");
        assert_ne!(colors.muted, colors.base, "{profile:?}");
        assert_ne!(colors.accent, colors.surface, "{profile:?}");
    }
}

#[test]
fn the_basic_profile_uses_only_the_named_colors_of_the_terminal() {
    let colors = Profile::Basic16.colors();
    for color in [colors.base, colors.surface, colors.text, colors.accent] {
        assert!(!matches!(color, Color::Rgb(..) | Color::Indexed(_)));
    }
}
