use sysdeck_core::vpn_options;

use super::*;

fn options(pairs: &[(&str, &str)]) -> Options {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn text(value: &str) -> Answer {
    Answer::Text(value.to_owned())
}

#[test]
fn only_the_plugins_we_know_have_rows() {
    assert!(fields("openvpn").is_some());
    assert!(fields("openconnect").is_some());
    assert!(fields("nobody").is_none());
    assert!(fields("").is_none());
}

#[test]
fn every_field_of_a_plugin_has_its_own_key_and_a_label() {
    for plugin in ["openvpn", "openconnect"] {
        let fields = fields(plugin).unwrap();
        let mut keys: Vec<_> = fields.iter().map(|f| f.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), fields.len(), "{plugin}");
        assert!(fields.iter().all(|f| f.label.starts_with("field_")));
        assert!(
            fields.iter().any(|f| f.required),
            "{plugin} needs a gateway"
        );
        assert!(
            fields
                .iter()
                .filter(|f| f.required)
                .all(|f| f.kind == Kind::Text)
        );
    }
}

#[test]
fn a_choice_offers_what_the_schema_knows_and_what_the_profile_has() {
    let protocol = &fields("openconnect").unwrap()[0];
    let known = choices(protocol, &options(&[("protocol", "gp")]));
    assert_eq!(known.len(), 7);
    assert_eq!(chosen(protocol, &options(&[("protocol", "gp")]), &known), 2);
    let odd = options(&[("protocol", "novel")]);
    let more = choices(protocol, &odd);
    assert_eq!(more.len(), 8);
    assert_eq!(more[7], ("novel".to_owned(), "novel".to_owned()));
    assert_eq!(chosen(protocol, &odd, &more), 7);
}

#[test]
fn what_is_not_there_is_the_first_choice() {
    let protocol = &fields("openconnect").unwrap()[0];
    let known = choices(protocol, &[]);
    assert_eq!(chosen(protocol, &[], &known), 0);
    let gateway = &fields("openconnect").unwrap()[1];
    assert!(choices(gateway, &[]).is_empty());
}

#[test]
fn the_rows_set_what_they_show_and_leave_the_rest_alone() {
    let fields = fields("openconnect").unwrap();
    let original = options(&[("gateway", "old.example"), ("lasttoken", "abc")]);
    let answers = [
        Answer::Choice("gp".into()),
        text(" vpn.example.org "),
        text("ca.pem"),
        text(""),
        text(""),
        text(""),
        text(""),
        Answer::Toggle(false),
        text(""),
    ];
    let merged = merge(fields, &original, &answers);
    assert_eq!(
        merged,
        options(&[
            ("gateway", "vpn.example.org"),
            ("lasttoken", "abc"),
            ("protocol", "gp"),
            ("cacert", "ca.pem"),
        ])
    );
}

#[test]
fn an_empty_text_removes_the_option() {
    let fields = fields("openconnect").unwrap();
    let original = options(&[("gateway", "x"), ("proxy", "p")]);
    let mut answers = vec![Answer::Choice("anyconnect".into()), text("x")];
    answers.extend((2..fields.len()).map(|_| text("")));
    let merged = merge(fields, &original, &answers);
    assert_eq!(
        merged,
        options(&[("gateway", "x"), ("protocol", "anyconnect")])
    );
}

#[test]
fn a_choice_is_always_written_even_when_it_is_the_first() {
    let protocol = &fields("openconnect").unwrap()[..1];
    let default = [Answer::Choice("anyconnect".into())];
    assert_eq!(
        merge(protocol, &[], &default),
        options(&[("protocol", "anyconnect")])
    );
    let had = options(&[("protocol", "gp")]);
    assert_eq!(
        merge(protocol, &had, &default),
        options(&[("protocol", "anyconnect")])
    );
    let other = [Answer::Choice("gp".into())];
    assert_eq!(merge(protocol, &[], &other), options(&[("protocol", "gp")]));
}

#[test]
fn a_switch_is_yes_when_on_and_no_only_if_it_was_there() {
    let on = [Answer::Toggle(true)];
    let off = [Answer::Toggle(false)];
    let empty: [(&str, &str); 0] = [];
    let toggle = &[fields("openconnect").unwrap()[7]];
    assert_eq!(
        merge(toggle, &[], &on),
        options(&[("enable_csd_trojan", "yes")])
    );
    assert_eq!(merge(toggle, &[], &off), options(&empty));
    let had = options(&[("enable_csd_trojan", "yes")]);
    assert_eq!(
        merge(toggle, &had, &off),
        options(&[("enable_csd_trojan", "no")])
    );
}

#[test]
fn answers_beyond_the_rows_are_ignored() {
    let gateway = &fields("openvpn").unwrap()[1..2];
    let merged = merge(gateway, &[], &[text("a"), text("ignored")]);
    assert_eq!(merged, options(&[("remote", "a")]));
}

const PLUGINS: [&str; 11] = [
    "vpnc",
    "pptp",
    "strongswan",
    "openvpn",
    "openconnect",
    "fortisslvpn",
    "sstp",
    "l2tp",
    "libreswan",
    "iodine",
    "ssh",
];

#[test]
fn every_plugin_we_list_has_rows_of_its_own() {
    for plugin in PLUGINS {
        let rows = fields(plugin).unwrap_or_else(|| panic!("{plugin} has no rows"));
        let mut keys: Vec<_> = rows.iter().map(|f| f.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), rows.len(), "{plugin} repeats a key");
        assert!(
            rows.iter().any(|f| f.required),
            "{plugin} has no required row"
        );
        assert!(rows.iter().all(|f| vpn_options::is_key(f.key)), "{plugin}");
    }
}

#[test]
fn every_label_is_in_the_catalogs() {
    for plugin in PLUGINS {
        for row in fields(plugin).unwrap() {
            for locale in ["en-US", "es-ES"] {
                let text = rust_i18n::t!(row.label, locale = locale);
                assert_ne!(text, row.label, "{} is missing in {locale}", row.label);
            }
        }
    }
}

#[test]
fn the_keys_are_the_ones_the_plugins_read() {
    let has = |plugin: &str, key: &str| fields(plugin).unwrap().iter().any(|f| f.key == key);
    for (plugin, key) in [
        ("openvpn", "username"),
        ("openvpn", "remote"),
        ("openconnect", "gateway"),
        ("openconnect", "enable_csd_trojan"),
        ("fortisslvpn", "trusted-cert"),
        ("sstp", "ignore-cert-warn"),
        ("l2tp", "ipsec-enabled"),
        ("l2tp", "user-auth-type"),
        ("libreswan", "right"),
        ("libreswan", "leftxauthusername"),
        ("iodine", "topdomain"),
        ("ssh", "remote-username"),
        ("ssh", "auth-type"),
        ("vpnc", "IPSec gateway"),
        ("vpnc", "Xauth username"),
        ("vpnc", "NAT Traversal Mode"),
        ("pptp", "require-mppe"),
        ("strongswan", "address"),
        ("strongswan", "method"),
        ("strongswan", "remote-identity"),
    ] {
        assert!(has(plugin, key), "{plugin} {key}");
    }
    assert!(
        !has("openvpn", "user-name"),
        "the user of OpenVPN is `username`"
    );
    assert!(
        !has("openconnect", "user-name"),
        "OpenConnect asks when it connects"
    );
}
