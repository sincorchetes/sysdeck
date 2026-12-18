use super::*;

#[test]
fn only_status_200_is_an_answer() {
    for code in [
        100, 201, 204, 301, 302, 307, 400, 401, 403, 404, 426, 500, 505,
    ] {
        let bytes = format!("HTTP/1.1 {code} Whatever\r\nLocation: /elsewhere\r\n\r\n");
        assert_eq!(read(bytes.as_bytes()), http(HttpError::Status(code)));
    }
    assert!(Error::Http(HttpError::Status(401)).needs_authorization());
    assert!(Error::Http(HttpError::Status(403)).needs_authorization());
    assert!(!Error::Http(HttpError::Status(500)).needs_authorization());
}

#[test]
fn a_bad_status_line_is_refused() {
    for line in [
        "",
        "HTTP/2 200 OK",
        "HTTP/1.1",
        "HTTP/1.1 20",
        "HTTP/1.1 2000 OK",
        "HTTP/1.1 abc OK",
        "HTTP/1.1 +20 OK",
        "HTTP/1.1  200 OK",
        "http/1.1 200 OK",
        "200 OK",
        "HTTP/1.1 200OK",
        "HTTP/0.9 200 OK",
    ] {
        let bytes = format!("{line}\r\nContent-Type: application/ipp\r\n\r\n");
        assert_eq!(
            read(bytes.as_bytes()),
            http(HttpError::BadStatusLine),
            "{line:?}"
        );
    }
    assert_eq!(
        read(b"HTTP/1.1 \xff\xfe 200\r\n\r\n"),
        http(HttpError::BadStatusLine)
    );
}

#[test]
fn the_answer_must_be_ipp() {
    for header in [
        "",
        "Content-Type: text/html\r\n",
        "Content-Type: application/ippx\r\n",
        "Content-Type: application/json\r\n",
        "Content-Type:\r\n",
    ] {
        let bytes = format!("HTTP/1.1 200 OK\r\n{header}Content-Length: 0\r\n\r\n");
        assert_eq!(
            read(bytes.as_bytes()),
            http(HttpError::NotIpp),
            "{header:?}"
        );
    }
    let twice = format!("{OK}Content-Type: application/ipp\r\nContent-Length: 0\r\n\r\n");
    assert_eq!(read(twice.as_bytes()), http(HttpError::BadHeader));
}

#[test]
fn lengths_that_are_not_plain_digits_are_refused() {
    for value in [
        "",
        "+2",
        "-2",
        "2 2",
        "0x2",
        "2.0",
        "２",
        "99999999999999999999",
        "1234567890123456789",
        "2,2",
        "abc",
    ] {
        let bytes = headed(&format!("Content-Length: {value}\r\n"));
        assert_eq!(read(&bytes), http(HttpError::BadContentLength), "{value:?}");
    }
}

#[test]
fn two_different_lengths_are_refused_and_the_same_one_twice_is_not() {
    assert_eq!(
        read(&headed("Content-Length: 2\r\nContent-Length: 3\r\n")),
        http(HttpError::BadContentLength)
    );
    assert_eq!(
        read(&headed("Content-Length: 2\r\nContent-Length: 2\r\n")).unwrap(),
        b"hi"
    );
}

#[test]
fn a_length_and_chunks_together_are_refused() {
    let bytes = headed("Content-Length: 2\r\nTransfer-Encoding: chunked\r\n");
    assert_eq!(read(&bytes), http(HttpError::BadHeader));
    let bytes = headed("Transfer-Encoding: chunked\r\nContent-Length: 2\r\n");
    assert_eq!(read(&bytes), http(HttpError::BadHeader));
}

#[test]
fn encodings_other_than_plain_chunked_are_refused() {
    for value in [
        "gzip",
        "gzip, chunked",
        "chunked, chunked",
        "identity",
        "chunked;q=1",
        "",
    ] {
        let bytes = headed(&format!("Transfer-Encoding: {value}\r\n"));
        assert_eq!(
            read(&bytes),
            http(HttpError::UnsupportedEncoding),
            "{value:?}"
        );
    }
    let twice = headed("Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked\r\n");
    assert_eq!(read(&twice), http(HttpError::UnsupportedEncoding));
    assert_eq!(
        read(&headed("Content-Encoding: gzip\r\nContent-Length: 2\r\n")),
        http(HttpError::UnsupportedEncoding)
    );
    assert_eq!(
        read(&headed(
            "Content-Encoding: identity\r\nContent-Length: 2\r\n"
        ))
        .unwrap(),
        b"hi"
    );
}

#[test]
fn a_length_larger_than_the_data_is_truncation() {
    let bytes = headed("Content-Length: 50\r\n");
    assert_eq!(read(&bytes), http(HttpError::Truncated));
    let huge = format!("{OK}Content-Length: {}\r\n\r\nshort", MAX_MESSAGE_BYTES + 1);
    assert_eq!(read(huge.as_bytes()), http(HttpError::BodyTooLarge));
}
