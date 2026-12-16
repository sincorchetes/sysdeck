use super::*;

fn list(pairs: &[(&str, &str)]) -> Options {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn a_plugin_option_has_a_plain_name() {
    for key in [
        "gateway",
        "trusted-cert",
        "pppd.lcp_echo",
        "A_1",
        "IPSec gateway",
        "IKE DH Group",
    ] {
        assert!(is_key(key), "{key}");
    }
    for key in [
        "",
        " lead",
        "trail ",
        "two  spaces",
        " ",
        "a\tb",
        "a=b",
        "n\u{e9}",
        "x\n",
        &"k".repeat(MAX_KEY + 1),
    ] {
        assert!(!is_key(key), "{key:?}");
    }
    assert!(is_key(&"k".repeat(MAX_KEY)));
}

#[test]
fn a_value_is_bounded_and_has_no_control_characters() {
    assert!(is_value(""));
    assert!(is_value("vpn.example.org:443"));
    assert!(is_value("caf\u{e9}"));
    assert!(!is_value("a\u{1b}[31m"));
    assert!(!is_value("two\nlines"));
    assert!(is_value(&"v".repeat(MAX_VALUE)));
    assert!(!is_value(&"v".repeat(MAX_VALUE + 1)));
}

#[test]
fn a_good_list_passes_and_each_fault_is_told_apart() {
    assert_eq!(
        validate(&list(&[
            ("gateway", "vpn.example.org"),
            ("user-name", "ana")
        ])),
        Ok(())
    );
    assert_eq!(validate(&[]), Ok(()));
    assert_eq!(validate(&list(&[("bad=key", "x")])), Err(Invalid::Key));
    assert_eq!(validate(&list(&[("key", "bad\u{7}")])), Err(Invalid::Value));
    assert_eq!(
        validate(&list(&[("a", "1"), ("a", "2")])),
        Err(Invalid::Duplicate)
    );
}

#[test]
fn only_so_many_options_are_accepted() {
    let many: Options = (0..=MAX_OPTIONS)
        .map(|n| (format!("k{n}"), String::new()))
        .collect();
    assert_eq!(validate(&many), Err(Invalid::TooMany));
    assert_eq!(validate(&many[..MAX_OPTIONS]), Ok(()));
}

#[test]
fn a_refused_edit_of_the_client_is_not_a_plugin_and_a_bus_reason_is_kept() {
    let edit = ClientError::Edit(crate::netconf::EditError::Invalid(
        crate::netconf::ConfigError::NoAddress,
    ));
    assert_eq!(OptionsError::from(edit), OptionsError::NotPlugin);
    let bus = ClientError::Bus("denied".into());
    assert_eq!(OptionsError::from(bus), OptionsError::Bus("denied".into()));
}
