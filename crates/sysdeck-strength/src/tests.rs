use super::*;

fn strength(password: &str) -> Strength {
    rate(password, &[]).strength
}

#[test]
fn what_is_short_or_common_or_made_of_one_kind_is_weak() {
    for weak in [
        "",
        "a",
        "password",
        "123456",
        "qwerty123",
        "aaaaaaaaaaaa",
        "abcdefghijkl",
        "Zx9!qW",
    ] {
        assert_eq!(strength(weak), Strength::Weak, "{weak:?}");
    }
}

#[test]
fn what_is_decent_but_not_long_or_not_unguessable_is_moderate() {
    for moderate in ["Tr0ub4dor&3", "Summer2024!", "Sysdeck2026"] {
        assert_eq!(strength(moderate), Strength::Moderate, "{moderate:?}");
    }
}

#[test]
fn what_is_long_and_not_what_people_choose_is_strong() {
    for strong in [
        "correct horse battery staple",
        "k9#Vq2!xLp7@mZ4w",
        "xK9$mP2vL8nQ",
        "contraseña-segura-para-mí-2026!",
    ] {
        assert_eq!(strength(strong), Strength::Strong, "{strong:?}");
    }
}

#[test]
fn the_levels_are_in_order() {
    assert!(Strength::Weak < Strength::Moderate && Strength::Moderate < Strength::Strong);
}

#[test]
fn the_length_counts_characters_and_not_bytes() {
    assert_eq!(
        strength("ñÑñÑñÑñ"),
        Strength::Weak,
        "seven characters, fourteen bytes"
    );
    // Ten characters of a good mix are not enough to be called strong.
    let ten = rate("xK9$mP2vL8", &[]);
    assert_eq!(ten.strength, Strength::Moderate);
    assert!(ten.reasons.contains(&Reason::Short));
    assert_eq!(strength("xK9$mP2vL8nQ"), Strength::Strong);
}

#[test]
fn it_says_why() {
    let has = |password: &str, reason: Reason| rate(password, &[]).reasons.contains(&reason);
    assert!(has("xK9$mP2", Reason::Short) && !has("xK9$mP2vL8nQ", Reason::Short));
    assert!(has("abcdefghijklmnop", Reason::OneKind) && !has("abcdefghijklmnoP", Reason::OneKind));
    assert!(has("xK9$mPPP2vL8nQ", Reason::Repeated) && !has("xK9$mPP2vL8nQ", Reason::Repeated));
    assert!(has("password", Reason::Guessable) && !has("k9#Vq2!xLp7@mZ4w", Reason::Guessable));
    assert_eq!(rate("k9#Vq2!xLp7@mZ4w", &[]).reasons, []);
}

#[test]
fn what_the_user_is_known_by_is_not_a_password() {
    let good = "Rex-Vault-Sysdeck-9x!Q";
    assert_eq!(strength(good), Strength::Strong);
    let own = rate(good, &["sysdeck"]);
    assert_eq!(own.strength, Strength::Moderate);
    assert!(own.reasons.contains(&Reason::HasOwn));
    // Short pieces and blanks are not something to look for.
    assert!(
        !rate(good, &["ex", "  ", ""])
            .reasons
            .contains(&Reason::HasOwn)
    );
    assert!(
        rate(good, &["  SYSDECK  "])
            .reasons
            .contains(&Reason::HasOwn)
    );
}

#[test]
fn a_very_long_password_is_rated_quickly_and_by_what_comes_first() {
    let start = std::time::Instant::now();
    let long = format!("{}{}", "xK9$mP2vL8nQ".repeat(30), "a".repeat(5000));
    assert_eq!(strength(&long), Strength::Strong);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    let head: String = long.chars().take(LONGEST).collect();
    assert_eq!(rate(&long, &[]).strength, rate(&head, &[]).strength);
}

#[test]
fn the_limits_are_the_ones_the_rules_say() {
    assert_eq!((SHORTEST, ENOUGH, LONGEST), (8, 12, 100));
    // Exactly at each limit.
    assert_eq!(strength("xK9$mP2"), Strength::Weak);
    assert_eq!(strength("xK9$mP2v"), Strength::Moderate);
    assert_eq!(strength("xK9$mP2vL8n"), Strength::Moderate);
    assert_eq!(strength("xK9$mP2vL8nQ"), Strength::Strong);
}

/// The language is one for the whole process, so what depends on it is run one at a time, each
/// with the language it says.
fn in_language<R>(locale: &str, run: impl FnOnce() -> R) -> R {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    rust_i18n::set_locale(locale);
    let done = run();
    rust_i18n::set_locale("en-US");
    done
}

#[test]
fn the_form_shows_the_bar_the_word_and_what_is_wrong() {
    in_language("en-US", || {
        assert_eq!(describe("", &[]), "none");
        assert_eq!(describe("k9#Vq2!xLp7@mZ4w", &[]), "■■■ strong");
        assert_eq!(
            describe("password", &[]),
            "■□□ weak (short, one kind of character, easy to guess)"
        );
        assert_eq!(describe("Tr0ub4dor&3", &[]), "■■□ moderate (short)");
    });
}

#[test]
fn the_words_are_in_the_language_of_the_user() {
    in_language("es-ES", || {
        assert_eq!(describe("", &[]), "ninguna");
        assert_eq!(describe("k9#Vq2!xLp7@mZ4w", &[]), "■■■ fuerte");
        assert!(describe("password", &[]).starts_with("■□□ débil"));
    });
}

#[test]
fn every_level_and_reason_has_its_word_and_the_catalogs_have_the_same_keys() {
    in_language("en-US", || {
        for strength in [Strength::Weak, Strength::Moderate, Strength::Strong] {
            assert!(!strength.word().starts_with("strength_"));
            assert_eq!(strength.bar().chars().count(), 3);
        }
        for reason in [
            Reason::Short,
            Reason::OneKind,
            Reason::Repeated,
            Reason::Guessable,
            Reason::HasOwn,
        ] {
            assert!(!reason.word().starts_with("reason_"), "{reason:?}");
        }
    });
    sysdeck_testutil::assert_same_keys(
        include_str!("../locales/en-US.yml"),
        include_str!("../locales/es-ES.yml"),
    );
}
