use super::*;

fn taken() -> Vec<String> {
    vec!["eth0".into(), "bond0".into()]
}

#[test]
fn a_name_is_letters_digits_and_a_few_signs_up_to_fifteen_characters() {
    for good in ["bond0", "b", "uplink-1", "a_b.c", "x".repeat(15).as_str()] {
        assert!(valid_name(good), "{good}");
    }
    for bad in [
        "",
        ".",
        "..",
        "has space",
        "a/b",
        "caf\u{e9}",
        "tab\t",
        "new\nline",
        "\x1b[2J",
        "x".repeat(16).as_str(),
    ] {
        assert!(!valid_name(bad), "{bad:?}");
    }
}

#[test]
fn a_good_bond_is_accepted_in_every_mode() {
    for mode in MODES {
        assert_eq!(check("bond1", mode, 2, &taken()), Ok(()), "{mode}");
    }
    assert!(MODES.contains(&DEFAULT_MODE));
}

#[test]
fn what_is_wrong_is_told_in_order() {
    assert_eq!(check("a b", "802.3ad", 2, &taken()), Err(Refusal::BadName));
    assert_eq!(
        check("bond0", "802.3ad", 2, &taken()),
        Err(Refusal::NameTaken)
    );
    assert_eq!(
        check("bond1", "round-robin", 2, &taken()),
        Err(Refusal::BadMode)
    );
    assert_eq!(
        check("bond1", "802.3ad", 0, &taken()),
        Err(Refusal::NoMembers)
    );
}

#[test]
fn the_number_of_members_is_bounded() {
    assert_eq!(check("bond1", "802.3ad", 1, &[]), Ok(()));
    assert_eq!(check("bond1", "802.3ad", MAX_MEMBERS, &[]), Ok(()));
    assert_eq!(
        check("bond1", "802.3ad", MAX_MEMBERS + 1, &[]),
        Err(Refusal::TooManyMembers)
    );
}
