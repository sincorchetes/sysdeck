use sysdeck_vault::Kind;

use super::*;
use crate::state::Item;

fn detail(attributes: &[(&str, &str)]) -> Detail {
    Detail {
        item: Item {
            id: "ab".repeat(16),
            kind: Kind::Password,
            name: "Mail".to_owned(),
            attributes: attributes
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        },
        created: 10,
        changed: 20,
    }
}

fn query(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn the_attributes_of_a_program_go_in_and_come_out_with_their_names() {
    let sent = query(&[("xdg:schema", "org.example.Mail"), ("Server", "imap")]);
    let held = encode(&sent, "text/plain").unwrap();
    assert_eq!(held.len(), 2);
    let pairs: Vec<(&str, &str)> = held.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let view = View::of(detail(&pairs));
    assert_eq!(view.attributes.into_iter().collect::<HashMap<_, _>>(), sent);
    assert_eq!(view.label, "Mail");
    assert_eq!((view.created, view.modified), (10, 20));
}

#[test]
fn an_entry_of_the_panel_shows_its_own_attributes_and_none_of_ours() {
    let view = View::of(detail(&[
        ("user", "ana"),
        ("url", "x.org"),
        ("ss.type", "a/b"),
    ]));
    assert_eq!(view.attributes.len(), 2);
    assert_eq!(view.attributes["user"], "ana");
    assert_eq!(view.content_type, "a/b");
    assert_eq!(View::of(detail(&[])).content_type, DEFAULT_TYPE);
}

#[test]
fn a_damaged_list_of_attributes_shows_only_what_is_not_ours() {
    let view = View::of(detail(&[("ss.attrs", "not json"), ("user", "ana")]));
    assert_eq!(view.attributes.len(), 1);
    assert_eq!(view.attributes["user"], "ana");
}

#[test]
fn a_query_matches_when_every_pair_is_there_and_an_empty_one_matches_all() {
    let view = View::of(detail(&[("user", "ana"), ("url", "x.org")]));
    assert!(view.matches(&query(&[])));
    assert!(view.matches(&query(&[("user", "ana")])));
    assert!(view.matches(&query(&[("user", "ana"), ("url", "x.org")])));
    assert!(!view.matches(&query(&[("user", "bob")])));
    assert!(!view.matches(&query(&[("user", "ana"), ("other", "x")])));
    assert!(!view.matches(&query(&[("User", "ana")])));
}

#[test]
fn exactly_means_these_attributes_and_no_others() {
    let view = View::of(detail(&[("user", "ana"), ("url", "x.org")]));
    assert!(view.is_exactly(&query(&[("user", "ana"), ("url", "x.org")])));
    assert!(!view.is_exactly(&query(&[("user", "ana")])));
    assert!(!view.is_exactly(&query(&[("user", "ana"), ("url", "x.org"), ("a", "b")])));
    assert!(!view.is_exactly(&query(&[("user", "ana"), ("url", "y.org")])));
}

#[test]
fn a_content_type_is_set_only_on_items_made_through_the_service() {
    let mut ours = encode(&query(&[]), "").unwrap();
    set_content_type(&mut ours, "application/x-thing").unwrap();
    assert_eq!(ours[CONTENT_TYPE], "application/x-thing");
    set_content_type(&mut ours, "").unwrap();
    assert_eq!(ours[CONTENT_TYPE], "application/x-thing");
    assert!(set_content_type(&mut ours, "a\nb").is_err());
    let mut panel = BTreeMap::from([("user".to_owned(), "ana".to_owned())]);
    set_content_type(&mut panel, "application/x-thing").unwrap();
    assert!(!panel.contains_key(CONTENT_TYPE));
}

#[test]
fn the_schema_is_what_the_attributes_say_or_the_generic_one() {
    let with = View::of(detail(&[("ss.attrs", r#"{"xdg:schema":"org.example.S"}"#)]));
    assert_eq!(with.schema(), "org.example.S");
    assert_eq!(View::of(detail(&[])).schema(), GENERIC_SCHEMA);
}

#[test]
fn what_is_too_much_or_not_text_is_refused() {
    let many: HashMap<String, String> = (0..=MOST_ATTRIBUTES)
        .map(|n| (format!("a{n}"), "v".to_owned()))
        .collect();
    assert!(encode(&many, "").is_err());
    let exactly: HashMap<String, String> = (0..MOST_ATTRIBUTES)
        .map(|n| (format!("a{n}"), "v".to_owned()))
        .collect();
    assert!(encode(&exactly, "").is_ok());
    assert!(encode(&query(&[("", "v")]), "").is_err());
    assert!(encode(&query(&[("a\nb", "v")]), "").is_err());
    assert!(encode(&query(&[("a", "v\u{7}")]), "").is_err());
    assert!(encode(&query(&[("a", "v")]), "text/\nplain").is_err());
    let name = |len: usize| "n".repeat(len);
    assert!(encode(&query(&[(&name(MOST_NAME), "v")]), "").is_ok());
    assert!(encode(&query(&[(&name(MOST_NAME + 1), "v")]), "").is_err());
    let value = |len: usize| "v".repeat(len);
    assert!(encode(&query(&[("a", &value(MOST_VALUE))]), "").is_ok());
    assert!(encode(&query(&[("a", &value(MOST_VALUE + 1))]), "").is_err());
    assert!(encode(&query(&[]), &"t".repeat(MOST_TYPE)).is_ok());
    assert!(encode(&query(&[]), &"t".repeat(MOST_TYPE + 1)).is_err());
}

#[test]
fn what_would_not_fit_the_vault_in_one_attribute_is_refused() {
    let wide: HashMap<String, String> = (0..4)
        .map(|n| {
            (
                format!("{n}{}", "n".repeat(MOST_NAME - 1)),
                "v".repeat(MOST_VALUE),
            )
        })
        .collect();
    assert!(encode(&wide, "").is_err());
    let almost: HashMap<String, String> = (0..2)
        .map(|n| {
            (
                format!("{n}{}", "n".repeat(MOST_NAME - 1)),
                "v".repeat(MOST_VALUE / 2),
            )
        })
        .collect();
    let held = encode(&almost, "").unwrap();
    assert!(held[ATTRIBUTES].len() <= MAX_ATTRIBUTE_VALUE);
}

#[test]
fn the_attributes_as_text_are_the_most_that_a_vault_value_takes_and_no_more() {
    // `{"a":"` and `","b":"` and `"}` are 15 bytes around the two values.
    let two = |second: usize| query(&[("a", &"v".repeat(MOST_VALUE)), ("b", &"v".repeat(second))]);
    let exactly = encode(&two(MAX_ATTRIBUTE_VALUE - 15 - MOST_VALUE), "").unwrap();
    assert_eq!(exactly[ATTRIBUTES].len(), MAX_ATTRIBUTE_VALUE);
    let one_more = two(MAX_ATTRIBUTE_VALUE - 15 - MOST_VALUE + 1);
    assert!(encode(&one_more, "").is_err());
}

#[test]
fn no_content_type_is_text() {
    let held = encode(&query(&[]), "").unwrap();
    assert_eq!(held[CONTENT_TYPE], DEFAULT_TYPE);
    let held = encode(&query(&[]), "application/x-thing").unwrap();
    assert_eq!(held[CONTENT_TYPE], "application/x-thing");
}
