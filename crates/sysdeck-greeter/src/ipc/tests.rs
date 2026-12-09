use std::io::Cursor;

use super::*;

fn framed(body: &str) -> Vec<u8> {
    let mut bytes = u32::try_from(body.len()).unwrap().to_ne_bytes().to_vec();
    bytes.extend_from_slice(body.as_bytes());
    bytes
}

fn answer(body: &str) -> io::Result<Response> {
    receive(&mut Cursor::new(framed(body)))
}

#[test]
fn a_request_goes_as_a_length_and_json_with_its_type() {
    let mut out = Vec::new();

    send(
        &mut out,
        &Request::CreateSession {
            username: "ana".into(),
        },
    )
    .unwrap();

    let body = br#"{"type":"create_session","username":"ana"}"#;
    assert_eq!(out[..4], u32::try_from(body.len()).unwrap().to_ne_bytes());
    assert_eq!(&out[4..], body);
}

#[test]
fn every_request_is_told_the_way_greetd_reads_it() {
    let json = |request| String::from_utf8(framed_request(&request)).unwrap();

    assert!(json(Request::CancelSession).ends_with(r#"{"type":"cancel_session"}"#));
    assert!(
        json(Request::PostAuthMessageResponse { response: None })
            .ends_with(r#"{"type":"post_auth_message_response","response":null}"#)
    );
    assert!(
        json(Request::StartSession {
            cmd: vec!["niri".into()],
            env: vec!["A=b".into()],
        })
        .ends_with(r#"{"type":"start_session","cmd":["niri"],"env":["A=b"]}"#)
    );
}

fn framed_request(request: &Request) -> Vec<u8> {
    let mut out = Vec::new();
    send(&mut out, request).unwrap();
    out[4..].to_vec()
}

#[test]
fn the_three_answers_of_greetd_are_understood() {
    assert_eq!(answer(r#"{"type":"success"}"#).unwrap(), Response::Success);
    assert_eq!(
        answer(r#"{"type":"error","error_type":"auth_error","description":"no"}"#).unwrap(),
        Response::Error {
            error_type: ErrorKind::AuthError,
            description: "no".into()
        }
    );
    assert_eq!(
        answer(
            r#"{"type":"auth_message","auth_message_type":"secret","auth_message":"Password: "}"#
        )
        .unwrap(),
        Response::AuthMessage {
            auth_message_type: MessageKind::Secret,
            auth_message: "Password: ".into()
        }
    );
}

#[test]
fn what_is_not_understood_is_an_error_and_not_a_panic() {
    for body in [
        r#"{"type":"surprise"}"#,
        r#"{"type":"error","error_type":"other","description":"x"}"#,
        "not json",
        "",
    ] {
        let error = answer(body).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{body}");
    }
}

#[test]
fn a_message_longer_than_the_limit_is_refused_before_it_is_read() {
    let mut bytes = u32::try_from(MAX_MESSAGE + 1)
        .unwrap()
        .to_ne_bytes()
        .to_vec();
    bytes.extend_from_slice(b"{}");

    let error = receive(&mut Cursor::new(bytes)).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn a_message_cut_short_is_an_error() {
    let mut bytes = framed(r#"{"type":"success"}"#);
    bytes.truncate(bytes.len() - 3);

    assert!(receive(&mut Cursor::new(bytes)).is_err());
}

#[test]
fn a_request_longer_than_the_limit_is_not_sent() {
    let mut out = Vec::new();

    let error = send(
        &mut out,
        &Request::CreateSession {
            username: "a".repeat(MAX_MESSAGE),
        },
    )
    .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert!(out.is_empty());
}
