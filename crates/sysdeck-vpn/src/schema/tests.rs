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
    assert!(fields("strongswan").is_none());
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
        text("ana"),
        text(""),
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
            (USER_NAME, "ana"),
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
    assert_eq!(merged, options(&[("gateway", "x")]));
}

#[test]
fn the_default_choice_is_not_written_unless_it_was_there() {
    let protocol = &fields("openconnect").unwrap()[..1];
    let default = [Answer::Choice("anyconnect".into())];
    assert_eq!(merge(protocol, &[], &default), options(&[]));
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
    let toggle = &[fields("openconnect").unwrap()[8]];
    assert_eq!(merge(toggle, &[], &on), options(&[("csd_enable", "yes")]));
    assert_eq!(merge(toggle, &[], &off), options(&empty));
    let had = options(&[("csd_enable", "yes")]);
    assert_eq!(merge(toggle, &had, &off), options(&[("csd_enable", "no")]));
}

#[test]
fn answers_beyond_the_rows_are_ignored() {
    let gateway = &fields("openvpn").unwrap()[1..2];
    let merged = merge(gateway, &[], &[text("a"), text("ignored")]);
    assert_eq!(merged, options(&[("remote", "a")]));
}
