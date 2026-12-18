use super::*;
use crate::limits::*;

mod framing;
mod hostile;

fn chunked(body: &str) -> Vec<u8> {
    format!("{OK}Transfer-Encoding: chunked\r\n\r\n{body}").into_bytes()
}

fn headed(extra: &str) -> Vec<u8> {
    format!("{OK}{extra}\r\nhi").into_bytes()
}

const OK: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\n";

pub(super) fn read(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    read_response(bytes)
}

pub(super) fn http(error: HttpError) -> Result<Vec<u8>, Error> {
    Err(Error::Http(error))
}

fn with_length(body: &[u8]) -> Vec<u8> {
    let mut bytes = format!("{OK}Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    bytes.extend(body);
    bytes
}

#[test]
fn the_request_is_a_post_of_application_ipp() {
    let mut out = Vec::new();
    write_request(&mut out, "/printers/hp", b"BODY").unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("POST /printers/hp HTTP/1.1\r\n"));
    assert!(text.contains("\r\nContent-Type: application/ipp\r\n"));
    assert!(text.contains("\r\nContent-Length: 4\r\n"));
    assert!(text.contains("\r\nHost: localhost\r\n"));
    assert!(text.contains("\r\nConnection: close\r\n"));
    assert!(text.ends_with("\r\n\r\nBODY"));
}

#[test]
fn a_resource_that_could_split_the_request_is_refused() {
    for resource in [
        "printers/hp",
        "/a b",
        "/a\r\nX: y",
        "/a\n",
        "",
        "/é",
        "/a\0",
    ] {
        let mut out = Vec::new();
        assert_eq!(
            write_request(&mut out, resource, b""),
            Err(HttpError::BadResource.into()),
            "{resource:?}"
        );
        assert!(out.is_empty());
    }
}

#[test]
fn a_failing_write_is_an_error() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    assert_eq!(
        write_request(&mut Broken, "/", b""),
        Err(Error::Io(std::io::ErrorKind::BrokenPipe))
    );
}

#[test]
fn a_body_with_a_length_is_read() {
    assert_eq!(read(&with_length(b"hello")).unwrap(), b"hello");
    assert_eq!(read(&with_length(b"")).unwrap(), b"");
}

#[test]
fn bytes_after_the_length_are_left_alone() {
    let mut bytes = with_length(b"abc");
    bytes.extend(b"EXTRA");
    assert_eq!(read(&bytes).unwrap(), b"abc");
}

#[test]
fn the_names_and_values_of_headers_are_read_loosely_where_it_is_safe() {
    let bytes = b"HTTP/1.0 200 \r\nCONTENT-TYPE:\tApplication/IPP ; charset=x\r\nx-other: 1\r\ncontent-length:  2  \r\n\r\nhi";
    assert_eq!(read(bytes).unwrap(), b"hi");
    let bytes = b"HTTP/1.1 200\r\nContent-Type: application/ipp\r\nContent-Length: 2\r\n\r\nhi";
    assert_eq!(read(bytes).unwrap(), b"hi");
}

#[test]
fn a_chunked_body_is_joined() {
    let bytes =
        format!("{OK}Transfer-Encoding: chunked\r\n\r\n3\r\nabc\r\nA\r\n0123456789\r\n0\r\n\r\n");
    assert_eq!(read(bytes.as_bytes()).unwrap(), b"abc0123456789");
}

#[test]
fn chunk_sizes_are_hexadecimal_in_either_case() {
    let bytes = format!(
        "{OK}Transfer-Encoding: Chunked\r\n\r\nb\r\n01234567890\r\nB\r\nabcdefghijk\r\n0\r\n\r\n"
    );
    assert_eq!(read(bytes.as_bytes()).unwrap().len(), 22);
}

#[test]
fn trailers_are_read_and_dropped() {
    let bytes = format!(
        "{OK}Transfer-Encoding: chunked\r\n\r\n2\r\nhi\r\n0\r\nX-Sum: 1\r\nX-Two: 2\r\n\r\n"
    );
    assert_eq!(read(bytes.as_bytes()).unwrap(), b"hi");
}

#[test]
fn a_body_with_no_length_runs_to_the_end() {
    let bytes = format!("{OK}\r\nuntil the end");
    assert_eq!(read(bytes.as_bytes()).unwrap(), b"until the end");
}

#[test]
fn the_body_is_bounded_in_every_framing() {
    let at_limit = vec![7u8; MAX_MESSAGE_BYTES];
    assert_eq!(
        read(&with_length(&at_limit)).unwrap().len(),
        MAX_MESSAGE_BYTES
    );
    let over = vec![7u8; MAX_MESSAGE_BYTES + 1];
    assert_eq!(read(&with_length(&over)), http(HttpError::BodyTooLarge));

    let mut bytes = format!("{OK}\r\n").into_bytes();
    bytes.extend(&at_limit);
    assert_eq!(read(&bytes).unwrap().len(), MAX_MESSAGE_BYTES);
    bytes.push(7);
    assert_eq!(read(&bytes), http(HttpError::BodyTooLarge));

    let chunks = |size: usize| {
        let mut bytes = format!("{OK}Transfer-Encoding: chunked\r\n\r\n{size:x}\r\n").into_bytes();
        bytes.extend(vec![7u8; size]);
        bytes.extend(b"\r\n0\r\n\r\n");
        bytes
    };
    assert_eq!(
        read(&chunks(MAX_MESSAGE_BYTES)).unwrap().len(),
        MAX_MESSAGE_BYTES
    );
    assert_eq!(
        read(&chunks(MAX_MESSAGE_BYTES + 1)),
        http(HttpError::BodyTooLarge)
    );
}

#[test]
fn many_small_chunks_still_count_toward_the_bound() {
    let mut bytes = format!("{OK}Transfer-Encoding: chunked\r\n\r\n").into_bytes();
    for _ in 0..=MAX_MESSAGE_BYTES / 1024 {
        bytes.extend(b"400\r\n");
        bytes.extend(vec![1u8; 1024]);
        bytes.extend(b"\r\n");
    }
    bytes.extend(b"0\r\n\r\n");
    assert_eq!(read(&bytes), http(HttpError::BodyTooLarge));
}
