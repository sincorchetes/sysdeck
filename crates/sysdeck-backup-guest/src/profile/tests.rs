#![allow(clippy::unwrap_used)]

use super::*;
use sysdeck_libvirt::DomainUuid;

const UUID: &str = "5d1c3a6e-0b0a-4e5b-9b61-7a2f3c0e8d11";
const OTHER: &str = "7a2f3c0e-8d11-4e5b-9b61-5d1c3a6e0b0a";

fn pin(n: u8) -> String {
    DiskPin::from_bytes([n; 32]).to_string()
}

fn line(uuid: &str, pin: &str, policy: &str, partial: &str) -> String {
    format!("{uuid} {pin} {policy} {partial}\n")
}

fn good() -> String {
    line(UUID, &pin(1), "continue", "refuse")
}

fn bad_line(text: &str) -> usize {
    match parse_profile(text) {
        Err(CodecError::Line { number, .. }) => number,
        other => panic!("a wrong line was expected, got {other:?}"),
    }
}

#[test]
fn a_line_is_a_machine_and_comments_and_blank_lines_are_nothing() {
    let text = format!(
        "# the machines of the workshop\n\n{}# another\n{}",
        good(),
        line(OTHER, &pin(2), "abort", "accept")
    );
    let machines = parse_profile(&text).unwrap();
    assert_eq!(machines.len(), 2);
    assert_eq!(machines[0].uuid, DomainUuid::parse(UUID).unwrap());
    assert_eq!(machines[0].pin, DiskPin::from_bytes([1; 32]));
    assert_eq!(machines[0].on_agent_failure, OnAgentFailure::Continue);
    assert!(!machines[0].accept_inconsistent);
    assert_eq!(machines[1].on_agent_failure, OnAgentFailure::Abort);
    assert!(machines[1].accept_inconsistent);
}

#[test]
fn an_empty_file_is_no_machines_and_the_last_line_needs_no_newline() {
    assert_eq!(parse_profile("").unwrap(), []);
    assert_eq!(parse_profile("# nothing\n").unwrap(), []);
    assert_eq!(parse_profile(good().trim_end()).unwrap().len(), 1);
}

#[test]
fn what_is_written_is_read_back_as_the_same_machines() {
    let machines = parse_profile(&format!(
        "{}{}",
        good(),
        line(OTHER, &pin(9), "abort", "accept")
    ))
    .unwrap();
    assert_eq!(parse_profile(&render_profile(&machines)).unwrap(), machines);
    assert_eq!(render_profile(&[]), "");
}

#[test]
fn a_line_that_is_not_exactly_the_four_words_makes_the_whole_file_an_error() {
    let p = pin(1);
    let upper = UUID.to_uppercase();
    let wrong = [
        format!("{UUID} {p} continue\n"),
        format!("{UUID} {p} continue refuse extra\n"),
        format!("{UUID}  {p} continue refuse\n"),
        format!(" {UUID} {p} continue refuse\n"),
        format!("{UUID} {p} continue refuse \n"),
        format!("{UUID}\t{p} continue refuse\n"),
        line(&upper, &p, "continue", "refuse"),
        line(
            "00000000-0000-0000-0000-000000000000",
            &p,
            "continue",
            "refuse",
        ),
        line("5d1c3a6e0b0a4e5b9b617a2f3c0e8d11", &p, "continue", "refuse"),
        line(UUID, &p[1..], "continue", "refuse"),
        line(UUID, &format!("{p}0"), "continue", "refuse"),
        line(UUID, &p.to_uppercase(), "continue", "refuse"),
        line(UUID, &"g".repeat(64), "continue", "refuse"),
        line(UUID, &p, "Continue", "refuse"),
        line(UUID, &p, "retry", "refuse"),
        line(UUID, &p, "continue", "yes"),
        line(UUID, &p, "continue", "Refuse"),
        format!(" # not a comment {UUID}\n"),
        "something\n".to_owned(),
    ];
    for text in wrong {
        assert!(
            matches!(
                parse_profile(&format!("{}{text}", good())),
                Err(CodecError::Line { number: 2, .. })
            ),
            "{text:?}"
        );
    }
}

#[test]
fn the_error_names_the_line_and_never_the_text() {
    let text = format!("# one\n\n{}oops secret\n", good());
    assert_eq!(bad_line(&text), 4);
    let CodecError::Line { what, .. } = parse_profile(&text).unwrap_err() else {
        unreachable!()
    };
    assert!(!what.contains("secret"));
    assert_eq!(
        CodecError::Line {
            number: 4,
            what: "x"
        }
        .to_string(),
        "line 4: x"
    );
}

#[test]
fn a_machine_twice_is_an_error_even_with_another_policy() {
    let text = format!("{}{}", good(), line(UUID, &pin(2), "abort", "accept"));
    assert_eq!(bad_line(&text), 2);
}

#[test]
fn only_plain_ascii_gets_in() {
    for text in [
        format!("{}\r\n", good().trim_end()),
        format!("# caf\u{e9}\n{}", good()),
        format!("# a\u{0}b\n{}", good()),
        format!("# a\u{1b}[31m\n{}", good()),
        format!("# a\u{202e}b\n{}", good()),
    ] {
        assert!(parse_profile(&text).is_err(), "{text:?}");
    }
    assert_eq!(bad_line(&format!("{}# a\tb\n", good())), 2);
}

#[test]
fn the_bounds_are_exact() {
    let many = |count: usize| -> String {
        (1..=count)
            .map(|n| {
                let uuid = format!("00000000-0000-0000-0000-{n:012x}");
                line(&uuid, &pin(1), "continue", "refuse")
            })
            .collect()
    };
    assert_eq!(
        parse_profile(&many(MAX_DOMAINS)).unwrap().len(),
        MAX_DOMAINS
    );
    assert_eq!(
        parse_profile(&many(MAX_DOMAINS + 1)),
        Err(CodecError::TooManyLines)
    );
    let room = MAX_PROFILE_BYTES - good().len();
    let padded = format!("{}# {}\n", good(), "x".repeat(room - 3));
    assert_eq!(padded.len(), MAX_PROFILE_BYTES);
    assert_eq!(parse_profile(&padded).unwrap().len(), 1);
    assert_eq!(
        parse_profile(&format!("{padded}#")),
        Err(CodecError::TooLarge)
    );
    // The largest a full profile can be fits.
    assert!(many(MAX_DOMAINS).len() < MAX_PROFILE_BYTES);
}
