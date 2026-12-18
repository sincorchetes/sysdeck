//! Each bound has a test at the limit and one over it, for the decoder and the encoder.

use super::*;
use crate::limits::*;

fn int() -> Vec<u8> {
    entry(0x21, "", &[0, 0, 0, 1])
}

fn nested(depth: usize) -> Value {
    let mut value = Value::Integer(1);
    for _ in 0..depth {
        value = Value::Collection(vec![Member {
            name: "m".into(),
            values: vec![value],
        }]);
    }
    value
}

fn text_message(kind: StringKind, len: usize) -> Message {
    one_group(vec![Attribute::string("t", kind, &"a".repeat(len))])
}

#[test]
fn the_whole_message_is_bounded() {
    let mut at_limit = raw(&[]);
    at_limit.pop();
    at_limit.push(0x03);
    at_limit.resize(MAX_MESSAGE_BYTES, 7);
    assert!(decode(&at_limit).is_ok());
    at_limit.push(7);
    assert_eq!(decode(&at_limit), Err(WireError::TooLarge("message")));
}

#[test]
fn groups_are_bounded() {
    let mut bytes = vec![1, 1, 0, 0, 0, 0, 0, 1];
    bytes.extend(std::iter::repeat_n(0x04, MAX_GROUPS));
    bytes.push(0x03);
    assert_eq!(decode(&bytes).unwrap().groups.len(), MAX_GROUPS);
    bytes.insert(8, 0x04);
    assert_eq!(decode(&bytes), Err(WireError::TooLarge("groups")));
}

#[test]
fn attributes_per_group_are_bounded() {
    let named = |i: usize| entry(0x21, &format!("a{i}"), &[0, 0, 0, 1]);
    let entries: Vec<_> = (0..MAX_ATTRIBUTES_PER_GROUP).map(named).collect();
    assert_eq!(
        decode(&raw(&entries)).unwrap().groups[0].attributes.len(),
        MAX_ATTRIBUTES_PER_GROUP
    );
    let mut entries = entries;
    entries.push(named(MAX_ATTRIBUTES_PER_GROUP));
    assert_eq!(
        decode(&raw(&entries)),
        Err(WireError::TooLarge("attributes"))
    );
}

#[test]
fn values_per_attribute_are_bounded() {
    let mut entries = vec![entry(0x21, "n", &[0, 0, 0, 1])];
    entries.extend((1..MAX_VALUES_PER_ATTRIBUTE).map(|_| int()));
    assert_eq!(
        decode(&raw(&entries)).unwrap().groups[0].attributes[0]
            .values
            .len(),
        MAX_VALUES_PER_ATTRIBUTE
    );
    entries.push(int());
    assert_eq!(decode(&raw(&entries)), Err(WireError::TooLarge("values")));
}

#[test]
fn members_and_member_values_are_bounded() {
    let begin = entry(0x34, "c", &[]);
    let end = entry(0x37, "", &[]);
    let member = |i: usize| [entry(0x4A, "", format!("m{i}").as_bytes()), int()].concat();
    let build = |count: usize| {
        let mut entries = vec![begin.clone()];
        entries.extend((0..count).map(&member));
        entries.push(end.clone());
        raw(&entries)
    };
    assert!(decode(&build(MAX_ATTRIBUTES_PER_GROUP)).is_ok());
    assert_eq!(
        decode(&build(MAX_ATTRIBUTES_PER_GROUP + 1)),
        Err(WireError::TooLarge("members"))
    );

    let values = |count: usize| {
        let mut entries = vec![begin.clone(), entry(0x4A, "", b"m")];
        entries.extend((0..count).map(|_| int()));
        entries.push(end.clone());
        raw(&entries)
    };
    assert!(decode(&values(MAX_VALUES_PER_ATTRIBUTE)).is_ok());
    assert_eq!(
        decode(&values(MAX_VALUES_PER_ATTRIBUTE + 1)),
        Err(WireError::TooLarge("values"))
    );
}

#[test]
fn text_lengths_are_bounded_by_kind() {
    let limits = [
        (StringKind::Text, MAX_TEXT_BYTES),
        (StringKind::Uri, MAX_URI_BYTES),
        (StringKind::Name, MAX_NAME_BYTES),
        (StringKind::Keyword, MAX_NAME_BYTES),
        (StringKind::UriScheme, MAX_NAME_BYTES),
        (StringKind::Charset, MAX_NAME_BYTES),
        (StringKind::NaturalLanguage, MAX_NAME_BYTES),
        (StringKind::MimeType, MAX_NAME_BYTES),
    ];
    for (kind, limit) in limits {
        let at = encode(&text_message(kind, limit)).unwrap();
        assert!(decode(&at).is_ok(), "{kind:?} at {limit}");
        assert_eq!(
            encode(&text_message(kind, limit + 1)),
            Err(WireError::TooLarge("text"))
        );
        let mut over = at.clone();
        let tag_at = over.iter().position(|&b| b == kind.tag()).unwrap();
        let len_at = tag_at + 1 + 2 + 1;
        over[len_at..len_at + 2].copy_from_slice(&((limit + 1) as u16).to_be_bytes());
        over.insert(over.len() - 1, b'a');
        assert_eq!(decode(&over), Err(WireError::TooLarge("text")), "{kind:?}");
    }
}

#[test]
fn octets_and_attribute_names_are_bounded() {
    let octets = |len: usize| entry(0x30, "n", &vec![9; len]);
    assert!(decode(&raw(&[octets(MAX_OCTETS_BYTES)])).is_ok());
    assert_eq!(
        decode(&raw(&[octets(MAX_OCTETS_BYTES + 1)])),
        Err(WireError::TooLarge("octets"))
    );
    let name = |len: usize| entry(0x21, &"n".repeat(len), &[0, 0, 0, 1]);
    assert!(decode(&raw(&[name(MAX_NAME_BYTES)])).is_ok());
    assert_eq!(
        decode(&raw(&[name(MAX_NAME_BYTES + 1)])),
        Err(WireError::TooLarge("name"))
    );
    let member = |len: usize| {
        raw(&[
            entry(0x34, "c", &[]),
            entry(0x4A, "", "m".repeat(len).as_bytes()),
            int(),
            entry(0x37, "", &[]),
        ])
    };
    assert!(decode(&member(MAX_NAME_BYTES)).is_ok());
    assert_eq!(
        decode(&member(MAX_NAME_BYTES + 1)),
        Err(WireError::TooLarge("name"))
    );
}

#[test]
fn collections_nest_up_to_the_limit() {
    let at_limit = one_group(vec![Attribute::single("c", nested(MAX_NESTING))]);
    let bytes = encode(&at_limit).unwrap();
    assert_eq!(decode(&bytes).unwrap(), at_limit);
    let over = one_group(vec![Attribute::single("c", nested(MAX_NESTING + 1))]);
    assert_eq!(encode(&over), Err(WireError::Nesting));
}

#[test]
fn a_hostile_nest_of_collections_stops_at_the_limit() {
    let mut entries = Vec::new();
    entries.push(entry(0x34, "c", &[]));
    for _ in 0..10_000 {
        entries.push(entry(0x4A, "", b"m"));
        entries.push(entry(0x34, "", &[]));
    }
    assert_eq!(decode(&raw(&entries)), Err(WireError::Nesting));
}

#[test]
fn the_encoder_refuses_what_the_decoder_would() {
    let long_name = "n".repeat(MAX_NAME_BYTES + 1);
    assert_eq!(
        encode(&one_group(vec![Attribute::integer(&long_name, 1)])),
        Err(WireError::BadLength("name"))
    );
    assert_eq!(
        encode(&one_group(vec![Attribute::integer("", 1)])),
        Err(WireError::BadLength("name"))
    );
    assert_eq!(
        encode(&one_group(vec![Attribute::new("n", vec![])])),
        Err(WireError::Empty("attribute"))
    );
    let many = vec![Value::Integer(1); MAX_VALUES_PER_ATTRIBUTE + 1];
    assert_eq!(
        encode(&one_group(vec![Attribute::new("n", many)])),
        Err(WireError::TooLarge("values"))
    );
    let attributes = (0..=MAX_ATTRIBUTES_PER_GROUP)
        .map(|i| Attribute::integer(&format!("a{i}"), 1))
        .collect();
    assert_eq!(
        encode(&one_group(attributes)),
        Err(WireError::TooLarge("attributes"))
    );
    let groups = (0..=MAX_GROUPS)
        .map(|_| Group::new(GroupKind::Job, vec![]))
        .collect();
    assert_eq!(encode(&message(groups)), Err(WireError::TooLarge("groups")));
    assert_eq!(
        encode(&one_group(vec![Attribute::string(
            "t",
            StringKind::Text,
            "a\0b"
        )])),
        Err(WireError::BadText("text"))
    );
    assert_eq!(
        encode(&one_group(vec![Attribute::single(
            "o",
            Value::Octets(vec![0; MAX_OCTETS_BYTES + 1])
        )])),
        Err(WireError::TooLarge("octets"))
    );
    let members = (0..=MAX_ATTRIBUTES_PER_GROUP)
        .map(|i| Member {
            name: format!("m{i}"),
            values: vec![Value::Integer(1)],
        })
        .collect();
    assert_eq!(
        encode(&one_group(vec![Attribute::single(
            "c",
            Value::Collection(members)
        )])),
        Err(WireError::TooLarge("members"))
    );
    let bad_member = Member {
        name: "m".into(),
        values: vec![],
    };
    assert_eq!(
        encode(&one_group(vec![Attribute::single(
            "c",
            Value::Collection(vec![bad_member])
        )])),
        Err(WireError::Empty("attribute"))
    );
}

#[test]
fn the_document_is_bounded() {
    let mut request = one_group(vec![]);
    request.data = vec![0; MAX_DOCUMENT_BYTES];
    assert!(encode(&request).is_ok());
    request.data.push(0);
    assert_eq!(encode(&request), Err(WireError::TooLarge("document")));
}

fn deep_on_the_wire(levels: usize) -> Vec<u8> {
    let mut entries = vec![entry(0x34, "c", &[])];
    for _ in 1..levels {
        entries.push(entry(0x4A, "", b"m"));
        entries.push(entry(0x34, "", &[]));
    }
    entries.push(entry(0x4A, "", b"m"));
    entries.push(int());
    entries.extend((0..levels).map(|_| entry(0x37, "", &[])));
    raw(&entries)
}

#[test]
fn the_decoder_stops_exactly_at_the_nesting_limit() {
    assert!(decode(&deep_on_the_wire(MAX_NESTING)).is_ok());
    assert_eq!(
        decode(&deep_on_the_wire(MAX_NESTING + 1)),
        Err(WireError::Nesting)
    );
}
