use super::*;
use crate::error::WireError;

mod exact;
mod fuzz;
mod hostile;
mod limits;

pub(super) fn message(groups: Vec<Group>) -> Message {
    Message {
        version: (1, 1),
        code: 0x000B,
        request_id: 7,
        groups,
        data: Vec::new(),
    }
}

pub(super) fn one_group(attributes: Vec<Attribute>) -> Message {
    message(vec![Group::new(GroupKind::Operation, attributes)])
}

/// One entry as it is on the wire.
pub(super) fn entry(tag: u8, name: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend((name.len() as u16).to_be_bytes());
    out.extend(name.as_bytes());
    out.extend((payload.len() as u16).to_be_bytes());
    out.extend(payload);
    out
}

/// A message of version 1.1, id 1, with one operation group around the entries.
pub(super) fn raw(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![1, 1, 0, 0x0B, 0, 0, 0, 1, 0x01];
    out.extend(entries.concat());
    out.push(0x03);
    out
}

fn round_trip(message: &Message) {
    let bytes = encode(message).unwrap();
    assert_eq!(&decode(&bytes).unwrap(), message);
}

#[test]
fn a_get_printers_request_has_the_bytes_of_rfc_8010() {
    let mut request = one_group(vec![
        Attribute::string("attributes-charset", StringKind::Charset, "utf-8"),
        Attribute::string(
            "attributes-natural-language",
            StringKind::NaturalLanguage,
            "en",
        ),
    ]);
    request.code = 0x4002;
    request.request_id = 1;
    let mut expected = vec![1, 1, 0x40, 0x02, 0, 0, 0, 1, 0x01];
    expected.extend(entry(0x47, "attributes-charset", b"utf-8"));
    expected.extend(entry(0x48, "attributes-natural-language", b"en"));
    expected.push(0x03);
    assert_eq!(encode(&request).unwrap(), expected);
    assert_eq!(decode(&expected).unwrap(), request);
}

#[test]
fn every_scalar_type_round_trips() {
    let values = vec![
        Value::Integer(-5),
        Value::Integer(i32::MAX),
        Value::Enum(4),
        Value::Boolean(true),
        Value::Boolean(false),
        Value::Octets(vec![0, 1, 2, 255]),
        Value::DateTime([7, 232, 12, 18, 10, 30, 5, 2, b'+', 1, 0]),
        Value::Resolution {
            cross_feed: 600,
            feed: 1200,
            units: 3,
        },
        Value::Range {
            lower: -1,
            upper: 99,
        },
        Value::OutOfBand(OutOfBand::Unsupported),
        Value::OutOfBand(OutOfBand::Unknown),
        Value::OutOfBand(OutOfBand::NoValue),
    ];
    for value in values {
        round_trip(&one_group(vec![Attribute::single("x", value)]));
    }
}

#[test]
fn every_string_kind_round_trips_with_its_tag() {
    let kinds = [
        (StringKind::Text, 0x41),
        (StringKind::Name, 0x42),
        (StringKind::Keyword, 0x44),
        (StringKind::Uri, 0x45),
        (StringKind::UriScheme, 0x46),
        (StringKind::Charset, 0x47),
        (StringKind::NaturalLanguage, 0x48),
        (StringKind::MimeType, 0x49),
    ];
    for (kind, tag) in kinds {
        assert_eq!(kind.tag(), tag);
        assert_eq!(StringKind::from_tag(tag), Some(kind));
        round_trip(&one_group(vec![Attribute::string("x", kind, "año ünï")]));
    }
    assert_eq!(StringKind::from_tag(0x43), None);
}

#[test]
fn every_group_kind_round_trips_with_its_tag() {
    let kinds = [
        (GroupKind::Operation, 1),
        (GroupKind::Job, 2),
        (GroupKind::Printer, 4),
        (GroupKind::Unsupported, 5),
        (GroupKind::Subscription, 6),
        (GroupKind::EventNotification, 7),
        (GroupKind::Resource, 8),
        (GroupKind::Document, 9),
        (GroupKind::System, 10),
    ];
    for (kind, tag) in kinds {
        assert_eq!(kind.tag(), tag);
        assert_eq!(GroupKind::from_tag(tag), Some(kind));
    }
    for tag in [0, 3, 11, 15] {
        assert_eq!(GroupKind::from_tag(tag), None);
    }
    let groups = kinds
        .iter()
        .map(|(kind, _)| Group::new(*kind, vec![Attribute::integer("n", 1)]))
        .collect();
    round_trip(&message(groups));
}

#[test]
fn attributes_with_many_values_keep_their_order() {
    let words = ["one", "two", "three"];
    let message = one_group(vec![
        Attribute::keywords("k", &words),
        Attribute::integer("after", 3),
    ]);
    let decoded = decode(&encode(&message).unwrap()).unwrap();
    let values: Vec<_> = decoded.groups[0].attributes[0]
        .values
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(values, words);
    assert_eq!(decoded, message);
}

#[test]
fn collections_nest_and_round_trip() {
    let inner = Value::Collection(vec![Member {
        name: "x-dimension".into(),
        values: vec![Value::Integer(21000)],
    }]);
    let outer = Value::Collection(vec![
        Member {
            name: "media-size".into(),
            values: vec![inner.clone()],
        },
        Member {
            name: "media-type".into(),
            values: vec![
                Value::text(StringKind::Keyword, "stationery"),
                Value::text(StringKind::Keyword, "plain"),
            ],
        },
        Member {
            name: "empty".into(),
            values: vec![Value::Collection(Vec::new())],
        },
    ]);
    let attribute = Attribute::new("media-col-database", vec![outer.clone(), outer]);
    round_trip(&message(vec![Group::new(
        GroupKind::Printer,
        vec![attribute, Attribute::integer("after", 1)],
    )]));
}

#[test]
fn collections_have_the_bytes_of_rfc_8010() {
    let value = Value::Collection(vec![Member {
        name: "n".into(),
        values: vec![Value::Integer(5)],
    }]);
    let bytes = encode(&one_group(vec![Attribute::single("c", value)])).unwrap();
    let mut expected = vec![1, 1, 0, 0x0B, 0, 0, 0, 7, 0x01];
    expected.extend(entry(0x34, "c", &[]));
    expected.extend(entry(0x4A, "", b"n"));
    expected.extend(entry(0x21, "", &[0, 0, 0, 5]));
    expected.extend(entry(0x37, "", &[]));
    expected.push(0x03);
    assert_eq!(bytes, expected);
}

#[test]
fn the_document_follows_the_attributes() {
    let mut request = one_group(vec![Attribute::integer("n", 1)]);
    request.data = b"%PDF-1.4 \x03\x01 binary".to_vec();
    let bytes = encode(&request).unwrap();
    assert!(bytes.ends_with(&request.data));
    assert_eq!(decode(&bytes).unwrap(), request);
}

#[test]
fn text_with_language_is_read_as_plain_text() {
    let mut payload = vec![0, 2];
    payload.extend(b"en");
    payload.extend([0, 5]);
    payload.extend(b"hello");
    let mut name_payload = vec![0, 5];
    name_payload.extend(b"en-us");
    name_payload.extend([0, 2]);
    name_payload.extend(b"hp");
    let bytes = raw(&[entry(0x35, "t", &payload), entry(0x36, "n", &name_payload)]);
    let decoded = decode(&bytes).unwrap();
    let attributes = &decoded.groups[0].attributes;
    assert_eq!(
        attributes[0].values,
        [Value::text(StringKind::Text, "hello")]
    );
    assert_eq!(attributes[1].values, [Value::text(StringKind::Name, "hp")]);
}

#[test]
fn the_accessors_answer_only_for_their_type() {
    assert_eq!(Value::Integer(3).as_i32(), Some(3));
    assert_eq!(Value::Enum(4).as_i32(), Some(4));
    assert_eq!(Value::Boolean(true).as_i32(), None);
    assert_eq!(Value::Boolean(true).as_bool(), Some(true));
    assert_eq!(Value::Integer(1).as_bool(), None);
    assert_eq!(Value::text(StringKind::Name, "a").as_str(), Some("a"));
    assert_eq!(Value::Integer(1).as_str(), None);
    let attribute = Attribute::boolean("b", false);
    assert_eq!(attribute.first(), Some(&Value::Boolean(false)));
    assert_eq!(Attribute::new("e", vec![]).first(), None);
}

#[test]
fn groups_are_found_by_kind_and_attributes_by_name() {
    let message = message(vec![
        Group::new(GroupKind::Operation, vec![Attribute::integer("a", 1)]),
        Group::new(GroupKind::Printer, vec![Attribute::integer("b", 2)]),
        Group::new(GroupKind::Printer, vec![Attribute::integer("c", 3)]),
    ]);
    assert_eq!(message.groups_of(GroupKind::Printer).count(), 2);
    assert_eq!(message.groups_of(GroupKind::Job).count(), 0);
    let group = &message.groups[1];
    assert_eq!(
        group.attribute("b").and_then(Attribute::first),
        Some(&Value::Integer(2))
    );
    assert!(group.attribute("a").is_none());
}

#[test]
fn version_two_is_accepted() {
    let mut bytes = raw(&[]);
    bytes[0] = 2;
    bytes[1] = 0;
    assert_eq!(decode(&bytes).unwrap().version, (2, 0));
}

#[test]
fn errors_say_what_is_wrong() {
    assert!(WireError::Nesting.to_string().contains("nest"));
    assert!(WireError::BadTag(0x99).to_string().contains("0x99"));
    assert!(WireError::BadVersion(3, 1).to_string().contains("3.1"));
}
