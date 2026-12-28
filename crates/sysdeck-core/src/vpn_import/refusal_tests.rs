//! What is refused in a WireGuard file, and why.

use super::{
    tests::{conf, key, text, with},
    *,
};

#[test]
fn what_a_file_needs_and_lacks_is_told() {
    let no_peer = format!(
        "[Interface]\nPrivateKey = {}\nAddress = 10.8.0.2/24\n",
        key('A')
    );
    let no_address = format!(
        "[Interface]\nPrivateKey = {}\n[Peer]\nPublicKey = {}\n",
        key('A'),
        key('E')
    );
    let no_private = format!(
        "[Interface]\nAddress = 10.8.0.2/24\n[Peer]\nPublicKey = {}\n",
        key('E')
    );
    let no_public = format!(
        "[Interface]\nPrivateKey = {}\nAddress = 10.8.0.2/24\n[Peer]\nEndpoint = a:1\n",
        key('A')
    );
    for (text, missing) in [
        ("# nothing\n".to_owned(), "[Interface]"),
        (no_peer, "[Peer]"),
        (no_address, "Address"),
        (no_private, "PrivateKey"),
        (no_public, "PublicKey"),
    ] {
        assert_eq!(wireguard("w", &text), Err(ImportError::Missing(missing)));
    }
}

#[test]
fn a_key_must_be_thirty_two_bytes_in_base64() {
    let bad = [
        "short=".to_owned(),
        format!("{}B=", "B".repeat(42)),
        format!("{}A", "A".repeat(43)),
        format!("{}!A=", "A".repeat(41)),
        format!("{}A==", "A".repeat(42)),
    ];
    for text in bad {
        let conf = with(&format!("PrivateKey = {text}"));
        let error = wireguard("w", &conf).unwrap_err();
        assert!(
            matches!(error, ImportError::Bad(_, "key"))
                || error == ImportError::Missing("PrivateKey"),
            "{text}: {error:?}"
        );
    }
    use super::wireguard::is_key;
    assert!(is_key(&key('A')) && is_key(&key('w')));
    assert!(!is_key(&key('B')), "its spare bits are not zero");
}

#[test]
fn values_that_are_not_what_the_setting_takes_are_refused_with_their_line() {
    for (extra, what) in [
        ("Address = nonsense", "address"),
        ("ListenPort = 0", "port"),
        ("ListenPort = 70000", "port"),
        ("ListenPort = 80x", "port"),
        ("MTU = 10", "number"),
        ("MTU = -1", "number"),
    ] {
        let error = wireguard("w", &with(extra)).unwrap_err();
        assert!(
            matches!(error, ImportError::Bad(_, found) if found == what),
            "{extra}: {error:?}"
        );
    }
    let bad_endpoint = |value: &str| {
        let text = format!(
            "[Interface]\nPrivateKey = {}\nAddress = 10.8.0.2/24\n[Peer]\nPublicKey = {}\nEndpoint = {value}\n",
            key('A'),
            key('E')
        );
        wireguard("w", &text)
    };
    for value in [
        "host",
        "host:0",
        "host:70000",
        "ho st:51820",
        ":51820",
        "a\x1b:1",
        "host:5x",
    ] {
        assert!(
            matches!(bad_endpoint(value), Err(ImportError::Bad(_, "endpoint"))),
            "{value:?}"
        );
    }
    assert!(bad_endpoint("[fd00::1]:51820").is_ok());
    assert!(bad_endpoint("10.0.0.1:51820").is_ok());
}

#[test]
fn the_line_of_a_mistake_is_told() {
    let text = with("MTU = 10");
    let line = text.lines().position(|l| l.starts_with("MTU")).unwrap() + 1;
    assert_eq!(wireguard("w", &text), Err(ImportError::Bad(line, "number")));
}

#[test]
fn the_structure_of_the_file_is_checked() {
    for (text, line) in [
        ("PrivateKey = x\n", 1),
        ("[Interface]\nnonsense\n", 2),
        ("[Bogus]\n", 1),
    ] {
        assert!(
            matches!(wireguard("w", text), Err(ImportError::Bad(n, _)) if n == line),
            "{text:?}"
        );
    }
    let twice = format!("{}[Interface]\n", with(""));
    assert!(matches!(
        wireguard("w", &twice),
        Err(ImportError::Bad(_, "section"))
    ));
}

#[test]
fn the_file_is_bounded_before_it_is_read() {
    assert_eq!(
        wireguard("w", &"#".repeat(MAX_FILE + 1)),
        Err(ImportError::TooLarge)
    );
    assert_eq!(
        wireguard("w", &"\n".repeat(MAX_LINES + 1)),
        Err(ImportError::TooLarge)
    );
    let many_peers = format!("{}{}", with(""), "[Peer]\n".repeat(17));
    assert_eq!(
        wireguard("w", &many_peers),
        Err(ImportError::TooMany("peers"))
    );
    let allowed = (0..70)
        .map(|i| format!("10.{i}.0.0/16"))
        .collect::<Vec<_>>()
        .join(", ");
    let long = with("").replace("10.8.0.0/24", &allowed);
    assert_eq!(
        wireguard("w", &long),
        Err(ImportError::TooMany("allowed addresses"))
    );
    let most = (0..8)
        .map(|i| format!("1.1.1.{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    assert!(
        wireguard("w", &with(&format!("DNS = {most}"))).is_ok(),
        "eight DNS servers are the most, and are taken"
    );
    let dns = (0..9)
        .map(|i| format!("1.1.1.{i}"))
        .collect::<Vec<_>>()
        .join(", ");
    assert_eq!(
        wireguard("w", &with(&format!("DNS = {dns}"))),
        Err(ImportError::TooMany("DNS servers"))
    );
}

#[test]
fn addresses_nobody_can_have_make_a_profile_that_cannot_be_saved() {
    let text = with("").replace("10.8.0.2/24", "0.0.0.0/24");
    assert_eq!(wireguard("w", &text), Err(ImportError::Invalid));
}

#[test]
fn the_name_comes_from_the_file_cleaned_and_the_interface_is_short() {
    assert_eq!(name_from("work"), "work");
    assert_eq!(name_from("a\x1b[2Jb"), "a?[2Jb");
    assert_eq!(name_from("  "), "vpn");
    assert_eq!(name_from(&"x".repeat(100)).chars().count(), 64);
    assert_eq!(interface_name("work vpn!"), "workvpn");
    assert_eq!(interface_name("a-very-long-vpn-name"), "a-very-long-vpn");
    for none in ["", "!!!", ".", ".."] {
        assert_eq!(interface_name(none), "vpn0", "{none:?}");
    }
    let imported = wireguard("my work vpn", &conf()).unwrap();
    assert_eq!(imported.name, "my work vpn");
    assert_eq!(
        text(&imported.settings["connection"], "interface-name"),
        "myworkvpn"
    );
}

#[test]
fn what_is_shown_of_an_import_never_has_the_keys() {
    let shown = format!("{:?}", wireguard("work", &conf()).unwrap());
    assert!(shown.contains("work") && !shown.contains(&key('A')));
}

#[test]
fn a_wireguard_file_is_recognized_by_its_interface_section() {
    assert!(looks_like_wireguard(&conf()));
    assert!(looks_like_wireguard("  [interface]  \n"));
    assert!(!looks_like_wireguard(
        "client\nremote vpn.example.com 1194\n"
    ));
}
