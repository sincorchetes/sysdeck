use super::*;

const OPENVPN: &str = "[VPN Connection]\nname=openvpn\nservice=org.freedesktop.NetworkManager.openvpn\nprogram=/x\n\n[GNOME]\nname=ignored\n";

fn plugin(name: &str) -> Plugin {
    Plugin {
        name: name.into(),
        service: format!("{SERVICE_PREFIX}{name}"),
    }
}

fn options(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect()
}

#[test]
fn a_name_file_gives_its_plugin_and_only_from_its_own_section() {
    assert_eq!(parse_name_file(OPENVPN), Some(plugin("openvpn")));
    let elsewhere = "[GNOME]\nname=x\nservice=org.freedesktop.NetworkManager.x\n";
    assert_eq!(parse_name_file(elsewhere), None);
}

#[test]
fn a_name_file_that_is_not_one_to_trust_is_left_out() {
    let with = |name: &str, service: &str| {
        parse_name_file(&format!(
            "[VPN Connection]\nname={name}\nservice={service}\n"
        ))
    };
    assert_eq!(with("a", "org.evil.service"), None, "not NetworkManager's");
    assert_eq!(with("a b", "org.freedesktop.NetworkManager.a"), None);
    assert_eq!(with("a", "org.freedesktop.NetworkManager.a.b"), None);
    assert_eq!(with("a\u{1b}", "org.freedesktop.NetworkManager.a"), None);
    assert_eq!(with("", "org.freedesktop.NetworkManager.a"), None);
    assert_eq!(parse_name_file("[VPN Connection]\nname=a\n"), None);
    let long = "a".repeat(MAX_NAME + 1);
    assert_eq!(with(&long, "org.freedesktop.NetworkManager.a"), None);
    assert!(with(&"a".repeat(MAX_NAME), "org.freedesktop.NetworkManager.a").is_some());
}

#[test]
fn plugins_are_ordered_without_repeats_and_bounded() {
    let found = arrange(vec![plugin("openvpn"), plugin("l2tp"), plugin("openvpn")]);
    assert_eq!(found, vec![plugin("l2tp"), plugin("openvpn")]);
    let many: Vec<Plugin> = (0..=MAX_PLUGINS)
        .map(|n| plugin(&format!("p{n}")))
        .collect();
    assert_eq!(arrange(many).len(), MAX_PLUGINS);
}

#[test]
fn openvpn_starts_with_its_connection_type_and_others_with_nothing() {
    let service = "org.freedesktop.NetworkManager.openvpn";
    assert_eq!(
        starting_options(service),
        options(&[("connection-type", "tls")])
    );
    assert!(starting_options("org.freedesktop.NetworkManager.l2tp").is_empty());
    assert!(starting_options("org.other.openvpn").is_empty());
}

#[test]
fn a_new_profile_is_a_vpn_that_never_connects_by_itself() {
    let service = "org.freedesktop.NetworkManager.openvpn";
    let settings =
        new_profile(" Work ", service, &options(&[("remote", "a.example")])).expect("a profile");
    let connection = &settings["connection"];
    assert_eq!(connection["id"].downcast_ref::<&str>().unwrap(), "Work");
    assert_eq!(connection["type"].downcast_ref::<&str>().unwrap(), "vpn");
    assert!(!connection["autoconnect"].downcast_ref::<bool>().unwrap());
    let vpn = &settings["vpn"];
    assert_eq!(vpn["service-type"].downcast_ref::<&str>().unwrap(), service);
    let data = HashMap::<String, String>::try_from(vpn["data"].try_clone().unwrap()).unwrap();
    assert_eq!(data["remote"], "a.example");
    assert!(settings.contains_key("ipv4") && settings.contains_key("ipv6"));
}

#[test]
fn the_user_name_goes_beside_the_data_and_not_in_it() {
    let service = "org.freedesktop.NetworkManager.l2tp";
    let settings = new_profile(
        "a",
        service,
        &options(&[("user-name", "ana"), ("gateway", "g")]),
    )
    .unwrap();
    let vpn = &settings["vpn"];
    assert_eq!(vpn["user-name"].downcast_ref::<&str>().unwrap(), "ana");
    let data = HashMap::<String, String>::try_from(vpn["data"].try_clone().unwrap()).unwrap();
    assert_eq!(data.len(), 1);
    let none = new_profile("a", service, &options(&[("user-name", "")])).unwrap();
    assert!(!none["vpn"].contains_key("user-name"));
}

#[test]
fn a_profile_with_a_bad_name_service_or_option_is_not_made() {
    let service = "org.freedesktop.NetworkManager.openvpn";
    assert!(new_profile("  ", service, &[]).is_none());
    assert!(new_profile("a\nb", service, &[]).is_none());
    assert!(new_profile(&"a".repeat(MAX_NAME + 1), service, &[]).is_none());
    assert!(new_profile(&"a".repeat(MAX_NAME), service, &[]).is_some());
    assert!(new_profile("a", "org.evil.openvpn", &[]).is_none());
    assert!(new_profile("a", "org.freedesktop.NetworkManager.", &[]).is_none());
    assert!(new_profile("a", service, &options(&[("bad key", "x")])).is_none());
}
