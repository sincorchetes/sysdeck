use super::*;

fn network(ssid: &str, strength: u8, active: bool) -> Network {
    Network {
        path: format!("/ap/{ssid}/{strength}"),
        ssid: ssid.into(),
        strength,
        security: Security::Wpa2,
        frequency_mhz: 2412,
        active,
        saved: None,
        saved_uuid: None,
    }
}

fn names(networks: &[Network]) -> Vec<&str> {
    networks.iter().map(|n| n.ssid.as_str()).collect()
}

#[test]
fn a_passphrase_is_eight_to_sixty_three_characters_or_a_sixty_four_digit_key() {
    assert!(!valid_passphrase("1234567"));
    assert!(valid_passphrase("12345678"));
    assert!(valid_passphrase(&"a b".repeat(21)));
    assert!(!valid_passphrase(&"x".repeat(64)), "64 must be hexadecimal");
    assert!(valid_passphrase(&"aF09".repeat(16)));
    assert!(!valid_passphrase(&"x".repeat(65)));
    assert!(!valid_passphrase(""));
}

#[test]
fn a_passphrase_with_control_or_non_ascii_characters_is_refused() {
    assert!(!valid_passphrase("password\n"));
    assert!(!valid_passphrase("contrase\u{f1}a1"));
}

#[test]
fn a_secret_only_exists_for_a_valid_passphrase_and_is_never_printed() {
    assert_eq!(Secret::for_security(Security::Wpa2, "short"), None);
    let secret = Secret::for_security(Security::Wpa2, "hunter2hunter2").unwrap();
    assert_eq!(secret.expose(), "hunter2hunter2");
    assert!(!format!("{secret:?}").contains("hunter2"));
}

#[test]
fn the_connected_network_comes_first_then_the_strongest() {
    let list = arrange(vec![
        network("weak", 20, false),
        network("home", 40, true),
        network("strong", 90, false),
    ]);
    assert_eq!(names(&list), ["home", "strong", "weak"]);
}

#[test]
fn equally_strong_networks_are_sorted_by_name_ignoring_case() {
    let list = arrange(vec![
        network("beta", 50, false),
        network("Alpha", 50, false),
    ]);
    assert_eq!(names(&list), ["Alpha", "beta"]);
}

#[test]
fn a_network_with_several_access_points_is_listed_once_by_the_strongest() {
    let list = arrange(vec![network("cafe", 30, false), network("cafe", 70, false)]);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].strength, 70);
}

#[test]
fn the_connected_access_point_wins_over_a_stronger_one_of_the_same_name() {
    let list = arrange(vec![network("cafe", 90, false), network("cafe", 30, true)]);
    assert_eq!(list.len(), 1);
    assert!(list[0].active);
}

#[test]
fn the_list_is_cut_at_the_limit_keeping_the_strongest() {
    let many = (0..MAX_NETWORKS + 10)
        .map(|i| network(&format!("n{i}"), u8::try_from(i % 100).unwrap(), false))
        .collect();
    let list = arrange(many);
    assert_eq!(list.len(), MAX_NETWORKS);
    assert!(list.windows(2).all(|w| w[0].strength >= w[1].strength));
}

#[test]
fn control_characters_in_a_name_are_replaced() {
    assert_eq!(clean_name(b"a\x1b[31mb\nc\x07"), "a?[31mb?c?");
    assert_eq!(clean_name("caf\u{e9}".as_bytes()), "caf\u{e9}");
}

#[test]
fn bytes_that_are_not_text_do_not_fail_the_name() {
    assert_eq!(clean_name(b"a\xffb"), "a\u{fffd}b");
}

#[test]
fn a_name_is_cut_at_the_limit_in_characters() {
    let long = "\u{e9}".repeat(MAX_NAME + 10);
    assert_eq!(clean_name(long.as_bytes()).chars().count(), MAX_NAME);
    let exact = "x".repeat(MAX_NAME);
    assert_eq!(clean_name(exact.as_bytes()), exact);
}

#[test]
fn a_wep_key_is_five_or_thirteen_characters_or_ten_or_twenty_six_hex_digits() {
    for good in [
        "abcde",
        "abcdefghijklm",
        "0123456789",
        "0123456789abcdef0123456789",
    ] {
        assert!(valid_wep_key(good), "{good}");
    }
    for bad in [
        "",
        "abcd",
        "abcdef",
        "012345678",
        "zzzzzzzzzz",
        "abcde\u{e9}",
    ] {
        assert!(!valid_wep_key(bad), "{bad}");
    }
    assert!(Secret::for_security(Security::Wep, "abcde").is_some());
    assert!(Secret::for_security(Security::Wep, "12345678").is_none());
    assert!(Secret::for_security(Security::Wpa2, "12345678").is_some());
}

#[test]
fn only_the_securities_with_a_shared_secret_ask_for_one() {
    for security in [Security::Wep, Security::Wpa, Security::Wpa2, Security::Wpa3] {
        assert!(security.needs_secret());
    }
    for security in [
        Security::Open,
        Security::Owe,
        Security::Enterprise,
        Security::Wpa3Enterprise,
    ] {
        assert!(!security.needs_secret());
    }
}
