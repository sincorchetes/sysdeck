#![allow(clippy::unwrap_used)]

use super::*;

const UUID: &str = "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11";

fn uuid(n: u128) -> DomainUuid {
    DomainUuid::from_bytes(n.to_be_bytes()).unwrap()
}

#[test]
fn what_may_be_frozen_is_written_and_read_back() {
    let machines = [uuid(1), DomainUuid::parse(UUID).unwrap(), uuid(3)];
    let text = render_frozen(&machines);
    assert_eq!(text.lines().count(), 3);
    assert!(text.starts_with("frozen=00000000-0000-0000-0000-000000000001\n"));
    assert_eq!(parse_frozen(&text).unwrap(), machines);
    assert_eq!(render_frozen(&[]), "");
    assert_eq!(parse_frozen("").unwrap(), []);
}

#[test]
fn a_line_that_is_not_a_frozen_machine_is_an_error_and_names_its_number() {
    for (text, number) in [
        (
            format!("frozen={UUID}\nfrozen={}\n", UUID.to_uppercase()),
            2,
        ),
        (format!("frozen={UUID}\n\n"), 2),
        (format!("frozen={UUID}\nfrozen=\n"), 2),
        (format!("frozen={UUID}\nthawed={UUID}\n"), 2),
        (format!("frozen={UUID}\n frozen={UUID}\n"), 2),
        (format!("frozen={UUID}\nfrozen={UUID} \n"), 2),
        (format!("frozen={UUID}\n{UUID}\n"), 2),
        (
            format!("frozen={UUID}\nfrozen=00000000-0000-0000-0000-000000000000\n"),
            2,
        ),
        (format!("frozen={UUID}\nfrozen={UUID}\n"), 2),
    ] {
        assert!(
            matches!(parse_frozen(&text), Err(CodecError::Line { number: n, .. }) if n == number),
            "{text:?}"
        );
    }
}

#[test]
fn only_plain_ascii_gets_in() {
    for text in [
        format!("frozen={UUID}\r\n"),
        format!("frozen={UUID}\u{0}\n"),
        "frozen=\u{e9}\n".to_owned(),
    ] {
        assert!(parse_frozen(&text).is_err(), "{text:?}");
    }
}

#[test]
fn the_bounds_are_exact() {
    let all: Vec<DomainUuid> = (1..=MAX_DOMAINS as u128).map(uuid).collect();
    let text = render_frozen(&all);
    assert!(text.len() <= MAX_FROZEN_BYTES);
    assert_eq!(parse_frozen(&text).unwrap().len(), MAX_DOMAINS);
    let more = format!("{text}frozen={}\n", uuid(999));
    assert_eq!(parse_frozen(&more), Err(CodecError::TooManyLines));
    assert_eq!(
        parse_frozen(&" ".repeat(MAX_FROZEN_BYTES + 1)),
        Err(CodecError::TooLarge)
    );
}
