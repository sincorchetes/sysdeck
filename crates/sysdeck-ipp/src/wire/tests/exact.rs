//! What the encoder accepts right at its limits, and reads back.

use super::*;
use crate::limits::*;

#[test]
fn a_name_of_exactly_the_limit_is_written_and_read_back() {
    let name = "n".repeat(MAX_NAME_BYTES);
    let message = one_group(vec![Attribute::integer(&name, 1)]);
    let bytes = encode(&message).unwrap();
    assert_eq!(decode(&bytes).unwrap(), message);
}

#[test]
fn a_member_name_of_exactly_the_limit_is_written_and_read_back() {
    let member = Member {
        name: "m".repeat(MAX_NAME_BYTES),
        values: vec![Value::Integer(1)],
    };
    let message = one_group(vec![Attribute::single(
        "c",
        Value::Collection(vec![member]),
    )]);
    assert_eq!(decode(&encode(&message).unwrap()).unwrap(), message);
}

#[test]
fn a_collection_of_exactly_the_limit_of_members_is_written_and_read_back() {
    let members = (0..MAX_ATTRIBUTES_PER_GROUP)
        .map(|i| Member {
            name: format!("m{i}"),
            values: vec![Value::Integer(1)],
        })
        .collect();
    let message = one_group(vec![Attribute::single("c", Value::Collection(members))]);
    assert_eq!(decode(&encode(&message).unwrap()).unwrap(), message);
}

#[test]
fn the_language_of_a_text_is_bounded_but_dropped() {
    let with = |language: usize| {
        let mut payload = (language as u16).to_be_bytes().to_vec();
        payload.extend(vec![b'a'; language]);
        payload.extend([0, 2, b'h', b'i']);
        decode(&raw(&[entry(0x35, "t", &payload)]))
    };
    let read = with(MAX_NAME_BYTES).unwrap();
    assert_eq!(
        read.groups[0].attributes[0].values,
        [Value::text(StringKind::Text, "hi")]
    );
    assert_eq!(
        with(MAX_NAME_BYTES + 1),
        Err(WireError::BadText("language"))
    );
}

#[test]
fn octets_of_exactly_the_limit_are_written_and_read_back() {
    let message = one_group(vec![Attribute::single(
        "o",
        Value::Octets(vec![5; MAX_OCTETS_BYTES]),
    )]);
    assert_eq!(decode(&encode(&message).unwrap()).unwrap(), message);
}

#[test]
fn values_and_attributes_of_exactly_the_limit_are_written_and_read_back() {
    let values = vec![Value::Integer(1); MAX_VALUES_PER_ATTRIBUTE];
    let message = one_group(vec![Attribute::new("n", values)]);
    assert_eq!(decode(&encode(&message).unwrap()).unwrap(), message);
    let attributes = (0..MAX_ATTRIBUTES_PER_GROUP)
        .map(|i| Attribute::integer(&format!("a{i}"), 1))
        .collect();
    let message = one_group(attributes);
    assert_eq!(decode(&encode(&message).unwrap()).unwrap(), message);
    let groups = (0..MAX_GROUPS)
        .map(|_| Group::new(GroupKind::Job, vec![]))
        .collect();
    let message = self::message(groups);
    assert_eq!(decode(&encode(&message).unwrap()).unwrap(), message);
}
