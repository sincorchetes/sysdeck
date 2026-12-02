use super::*;

fn hints(list: &[&str]) -> Vec<String> {
    list.iter().map(|h| (*h).to_owned()).collect()
}

#[test]
fn only_the_sections_with_a_main_secret_are_answered() {
    for setting in ["802-11-wireless-security", "802-1x", "wireguard", "vpn"] {
        assert!(supported(setting), "{setting}");
    }
    for setting in ["connection", "ipv4", "gsm", "", "vpn "] {
        assert!(!supported(setting), "{setting:?}");
    }
}

#[test]
fn without_hints_the_main_secret_of_the_section_is_asked() {
    assert_eq!(fields("802-11-wireless-security", &[]), ["psk"]);
    assert_eq!(fields("vpn", &[]), ["password"]);
    assert_eq!(fields("wireguard", &[]), ["private-key"]);
    assert_eq!(fields("802-1x", &[]), ["password"]);
    assert!(fields("gsm", &[]).is_empty());
}

#[test]
fn the_hints_that_name_secrets_are_what_is_asked_in_their_order() {
    assert_eq!(
        fields("vpn", &hints(&["password", "cert-pass"])),
        ["password", "cert-pass"]
    );
    assert_eq!(
        fields("802-1x", &hints(&["pin", "password"])),
        ["pin", "password"]
    );
}

#[test]
fn a_hint_that_is_not_fit_to_be_asked_is_left_out_and_nothing_left_means_the_default() {
    let odd = hints(&[
        "x-vpn-message:hi",
        "",
        "Has Space",
        "a/b",
        "UPPER",
        &"k".repeat(65),
    ]);
    assert_eq!(fields("vpn", &odd), ["password"]);
    assert_eq!(
        fields(
            "802-11-wireless-security",
            &hints(&["psk", "ssid", "key-mgmt"])
        ),
        ["psk"],
        "only secrets of the section are asked for"
    );
}

#[test]
fn the_same_secret_is_asked_once_and_no_more_than_the_limit() {
    assert_eq!(
        fields("vpn", &hints(&["password", "password"])),
        ["password"]
    );
    let many: Vec<String> = (0..20).map(|i| format!("secret{i}")).collect();
    assert_eq!(fields("vpn", &many).len(), MAX_FIELDS);
}

#[test]
fn what_a_plugin_says_is_cleaned_and_bounded() {
    assert_eq!(
        message(&hints(&["password", "x-vpn-message:Enter the code"])).as_deref(),
        Some("Enter the code")
    );
    assert_eq!(
        message(&hints(&["x-vpn-message:a\x1b[2Jb\n"])).as_deref(),
        Some("a [2Jb ")
    );
    assert_eq!(message(&hints(&["x-vpn-message:   "])), None);
    assert_eq!(message(&hints(&["password"])), None);
    let long = format!("x-vpn-message:{}", "m".repeat(1000));
    assert_eq!(message(&[long]).unwrap().chars().count(), MAX_HINT);
}

#[test]
fn a_vpn_answer_keeps_its_secrets_in_one_map_and_the_rest_as_properties() {
    let keys = hints(&["password", "cert-pass"]);
    let answer = reply("vpn", &keys, hints(&["one", "two"]));
    let secrets =
        HashMap::<String, String>::try_from(answer["vpn"]["secrets"].try_clone().unwrap()).unwrap();
    assert_eq!(secrets["password"], "one");
    assert_eq!(secrets["cert-pass"], "two");
    let wifi = reply(
        "802-11-wireless-security",
        &hints(&["psk"]),
        hints(&["hunter2hunter2"]),
    );
    let psk: &str = wifi["802-11-wireless-security"]["psk"]
        .downcast_ref()
        .unwrap();
    assert_eq!(psk, "hunter2hunter2");
}
