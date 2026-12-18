mod common;

use std::time::{Duration, Instant};

use common::*;
use sysdeck_ipp::{
    Error, HttpError, WireError,
    codes::Status,
    wire::{Attribute, StringKind},
};

fn error_of(reply: Reply) -> Error {
    let fake = serve(vec![reply]);
    fake.client().get_printers().unwrap_err()
}

fn http_with(headers: &str, body: &[u8]) -> Reply {
    let mut bytes =
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\n{headers}\r\n").into_bytes();
    bytes.extend(body);
    Reply::Raw(bytes)
}

fn operation_with_message(status: u16, message: &str) -> Reply {
    let mut group = operation_group();
    group.attributes.push(Attribute::string(
        "status-message",
        StringKind::Text,
        message,
    ));
    Reply::Ipp(status, vec![group])
}

#[test]
fn a_forbidden_answer_says_authorization_is_needed() {
    for status in [0x0401, 0x0402, 0x0403] {
        let error = error_of(operation_with_message(status, "no"));
        assert!(matches!(error, Error::Ipp { status: Status(s), .. } if s == status));
        assert!(error.needs_authorization(), "{status:#x}");
    }
}

#[test]
fn other_errors_do_not_ask_for_authorization() {
    for status in [0x0400, 0x0404, 0x0406, 0x0500, 0x0507] {
        assert!(
            !error_of(operation_with_message(status, "x")).needs_authorization(),
            "{status:#x}"
        );
    }
    assert!(!Error::NotRunning.needs_authorization());
}

#[test]
fn the_status_message_is_sanitized_and_cut() {
    let hostile = format!("\u{1b}]52;c;Zm9v\u{7}{}", "m".repeat(1000));
    let Error::Ipp { status, message } = error_of(operation_with_message(0x0406, &hostile)) else {
        panic!("not an IPP error")
    };
    assert_eq!(status, Status::NOT_FOUND);
    assert!(!message.as_str().chars().any(char::is_control));
    assert_eq!(message.as_str().chars().count(), 255);
}

#[test]
fn an_error_without_a_message_has_an_empty_one() {
    let Error::Ipp { message, .. } = error_of(Reply::Ipp(0x0500, vec![operation_group()])) else {
        panic!("not an IPP error")
    };
    assert!(message.is_empty());
}

#[test]
fn successful_variants_are_successes() {
    for status in [0x0000, 0x0001, 0x0002] {
        let fake = serve(vec![Reply::Ipp(status, vec![operation_group()])]);
        assert!(fake.client().get_printers().is_ok(), "{status:#x}");
    }
    let fake = serve(vec![Reply::Ipp(0x0100, vec![operation_group()])]);
    assert!(fake.client().get_printers().is_err());
}

#[test]
fn an_answer_for_another_request_is_refused() {
    let message = sysdeck_ipp::wire::Message {
        version: (1, 1),
        code: 0,
        request_id: 999,
        groups: vec![operation_group()],
        data: vec![],
    };
    let body = sysdeck_ipp::wire::encode(&message).unwrap();
    assert!(matches!(
        error_of(Reply::Raw(http_ok(&body))),
        Error::Wire(WireError::Misplaced(_))
    ));
}

#[test]
fn http_errors_are_not_followed_or_retried() {
    let redirect = Reply::Raw(b"HTTP/1.1 301 Moved\r\nLocation: http://evil/\r\n\r\n".to_vec());
    assert_eq!(error_of(redirect), Error::Http(HttpError::Status(301)));
    let upgrade = Reply::Raw(b"HTTP/1.1 426 Upgrade Required\r\nUpgrade: TLS/1.2\r\n\r\n".to_vec());
    assert_eq!(error_of(upgrade), Error::Http(HttpError::Status(426)));
    let denied =
        Reply::Raw(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic\r\n\r\n".to_vec());
    assert!(error_of(denied).needs_authorization());
}

#[test]
fn garbage_where_ipp_should_be_is_an_error() {
    assert!(matches!(
        error_of(http_with("Content-Length: 5\r\n", b"hello")),
        Error::Wire(_)
    ));
    assert!(matches!(
        error_of(http_with("Content-Length: 0\r\n", b"")),
        Error::Wire(WireError::Truncated)
    ));
    assert!(matches!(
        error_of(Reply::Raw(b"not http at all\r\n\r\n".to_vec())),
        Error::Http(HttpError::BadStatusLine)
    ));
    assert!(matches!(
        error_of(Reply::Raw(Vec::new())),
        Error::Http(HttpError::Truncated)
    ));
}

#[test]
fn a_chunked_answer_works_end_to_end() {
    let message = sysdeck_ipp::wire::Message {
        version: (1, 1),
        code: 0,
        request_id: 1,
        groups: vec![operation_group(), printer_group("hp")],
        data: vec![],
    };
    let body = sysdeck_ipp::wire::encode(&message).unwrap();
    let (first, second) = body.split_at(10);
    let mut chunked = format!("{:x}\r\n", first.len()).into_bytes();
    chunked.extend(first);
    chunked.extend(format!("\r\n{:x}\r\n", second.len()).into_bytes());
    chunked.extend(second);
    chunked.extend(b"\r\n0\r\n\r\n");
    let fake = serve(vec![http_with("Transfer-Encoding: chunked\r\n", &chunked)]);
    assert_eq!(fake.client().get_printers().unwrap().len(), 1);
}

#[test]
fn a_four_gigabyte_answer_is_refused_by_its_header() {
    let started = Instant::now();
    let error = error_of(http_with("Content-Length: 4294967296\r\n", b"x"));
    assert_eq!(error, Error::Http(HttpError::BodyTooLarge));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_huge_chunk_is_refused_by_its_size() {
    let error = error_of(http_with(
        "Transfer-Encoding: chunked\r\n",
        b"FFFFFFFF\r\nabc",
    ));
    assert_eq!(error, Error::Http(HttpError::BodyTooLarge));
}

#[test]
fn an_endless_attribute_stream_stops_at_the_bound() {
    let mut group = vec![0x01u8];
    for i in 0..100_000u32 {
        let name = format!("a{i}");
        group.extend([0x21, 0, name.len() as u8]);
        group.extend(name.as_bytes());
        group.extend([0, 4, 0, 0, 0, 1]);
    }
    let mut body = vec![1, 1, 0, 0, 0, 0, 0, 1];
    body.extend(&group);
    body.push(3);
    assert!(body.len() > 1 << 20);
    assert_eq!(
        error_of(http_with(
            &format!("Content-Length: {}\r\n", body.len()),
            &body
        )),
        Error::Http(HttpError::BodyTooLarge)
    );
    let mut within = body[..(1 << 20) - 100].to_vec();
    within.extend([0x03]);
    let error = error_of(http_with(
        &format!("Content-Length: {}\r\n", within.len()),
        &within,
    ));
    assert_eq!(error, Error::Wire(WireError::TooLarge("attributes")));
}

#[test]
fn every_call_opens_its_own_connection_so_no_state_survives_an_error() {
    let fake = serve(vec![Reply::Raw(b"garbage".to_vec()), ok(vec![])]);
    let client = fake.client();
    assert!(client.get_printers().is_err());
    assert!(client.get_printers().is_ok(), "the next call starts clean");
    assert_eq!(fake.finish().len(), 2, "two connections, two requests");
}
