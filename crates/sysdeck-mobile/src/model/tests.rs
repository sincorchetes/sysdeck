use super::*;

fn modem(name: &str, state: LinkState) -> Modem {
    Modem {
        path: format!("/d/{name}"),
        name: name.into(),
        state,
        operator: None,
        technology: Technology::Unknown,
        signal: None,
        lock: Lock::None,
        sim: None,
        addresses: vec![],
    }
}

fn profile(name: &str) -> Profile {
    Profile {
        path: format!("/p/{name}"),
        uuid: Some(format!("uuid-{name}")),
        gsm: GsmProfile {
            name: name.into(),
            apn: String::new(),
            username: String::new(),
            password: None,
            pin: None,
            home_only: false,
            number: String::new(),
        },
    }
}

#[test]
fn connected_modems_come_first_then_by_name_and_profiles_by_name() {
    let snapshot = arrange(
        vec![
            modem("zeta", LinkState::Disconnected),
            modem("Alpha", LinkState::Disconnected),
            modem("mid", LinkState::Connected),
        ],
        vec![profile("beta"), profile("Alfa")],
    );
    let names: Vec<_> = snapshot.modems.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["mid", "Alpha", "zeta"]);
    let profiles: Vec<_> = snapshot
        .profiles
        .iter()
        .map(|p| p.gsm.name.as_str())
        .collect();
    assert_eq!(profiles, ["Alfa", "beta"]);
}

#[test]
fn the_list_is_modems_then_profiles_each_with_its_own_key() {
    let snapshot = arrange(vec![modem("a", LinkState::Connected)], vec![profile("p")]);
    assert_eq!(snapshot.rows(), [Row::Modem(0), Row::Profile(0)]);
    assert_eq!(snapshot.key(Row::Modem(0)), "m:/d/a");
    assert_eq!(snapshot.key(Row::Profile(0)), "p:/p/p");
}

#[test]
fn the_modems_are_cut_at_the_limit() {
    let many = (0..MAX_MODEMS + 3)
        .map(|n| modem(&format!("m{n:02}"), LinkState::Disconnected))
        .collect();
    assert_eq!(arrange(many, vec![]).modems.len(), MAX_MODEMS);
}

#[test]
fn a_pin_is_four_to_eight_digits_and_never_shows_in_debug() {
    assert!(Pin::new("1234").is_some() && Pin::new("12345678").is_some());
    for bad in ["", "123", "123456789", "12a4"] {
        assert!(Pin::new(bad).is_none(), "{bad:?}");
    }
    assert!(!format!("{:?}", Pin::new("1234").unwrap()).contains("1234"));
}

#[test]
fn names_are_cleaned_and_bounded() {
    assert_eq!(clean("a\u{1b}b"), "a?b");
    assert_eq!(clean(&"n".repeat(MAX_NAME + 9)).chars().count(), MAX_NAME);
}
