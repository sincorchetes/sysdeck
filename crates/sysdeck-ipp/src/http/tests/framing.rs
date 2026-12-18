use super::*;

#[test]
fn chunk_sizes_with_tricks_are_refused() {
    for size in [
        "",
        ";",
        "3;ext=1",
        "0x3",
        "+3",
        "-3",
        " 3",
        "3 ",
        "g",
        "123456789",
        "FFFFFFFFFF",
        "３",
    ] {
        let bytes = chunked(&format!("{size}\r\nabc\r\n0\r\n\r\n"));
        assert_eq!(read(&bytes), http(HttpError::BadChunk), "{size:?}");
    }
}

#[test]
fn the_biggest_chunk_size_does_not_allocate_that_much() {
    assert_eq!(
        read(&chunked("FFFFFFFF\r\nabc")),
        http(HttpError::BodyTooLarge)
    );
    assert_eq!(
        read(&chunked("7FFFFFFF\r\nabc")),
        http(HttpError::BodyTooLarge)
    );
}

#[test]
fn a_chunk_that_lies_is_truncation_or_bad() {
    assert_eq!(read(&chunked("5\r\nabc")), http(HttpError::Truncated));
    assert_eq!(
        read(&chunked("3\r\nabcXX0\r\n\r\n")),
        http(HttpError::BadChunk)
    );
    assert_eq!(
        read(&chunked("3\r\nabc\n0\r\n\r\n")),
        http(HttpError::BadChunk)
    );
    assert_eq!(read(&chunked("3\r\nabc")), http(HttpError::Truncated));
    assert_eq!(read(&chunked("3\r\nabc\r\n")), http(HttpError::Truncated));
    assert_eq!(
        read(&chunked("3\r\nabc\r\n0\r\n")),
        http(HttpError::Truncated)
    );
    assert_eq!(read(&chunked("")), http(HttpError::Truncated));
}

#[test]
fn a_bare_line_feed_ends_nothing() {
    assert_eq!(
        read(&chunked("3\nabc\r\n0\r\n\r\n")),
        http(HttpError::BadHeader)
    );
    assert_eq!(
        read(b"HTTP/1.1 200 OK\nContent-Type: application/ipp\r\n\r\n"),
        http(HttpError::BadHeader)
    );
    assert_eq!(
        read(b"HTTP/1.1 200 OK\r\nContent-Type: application/ipp\nX: 1\r\n\r\n"),
        http(HttpError::BadHeader)
    );
}

#[test]
fn nul_and_lone_carriage_returns_in_a_header_are_refused() {
    assert_eq!(read(&headed("X: a\0b\r\n")), http(HttpError::BadHeader));
    assert_eq!(read(&headed("X: a\rb\r\n")), http(HttpError::BadHeader));
}

#[test]
fn malformed_headers_are_refused() {
    for header in [
        "no colon\r\n",
        ": empty name\r\n",
        "bad name: 1\r\n",
        "\u{e9}: 1\r\n",
        " leading: 1\r\n",
    ] {
        assert_eq!(
            read(&headed(header)),
            http(HttpError::BadHeader),
            "{header:?}"
        );
    }
    assert_eq!(
        read(b"HTTP/1.1 200 OK\r\nX: \xff\xfe\r\n\r\n"),
        http(HttpError::BadHeader)
    );
}

#[test]
fn headers_are_bounded_in_lines_and_in_bytes() {
    let many = |count: usize| {
        let mut bytes = OK.as_bytes().to_vec();
        for i in 0..count {
            bytes.extend(format!("X-{i}: v\r\n").bytes());
        }
        bytes.extend(b"Content-Length: 0\r\n\r\n");
        bytes
    };
    assert!(read(&many(MAX_HEADER_LINES - 3)).is_ok());
    assert_eq!(
        read(&many(MAX_HEADER_LINES - 2)),
        http(HttpError::HeadersTooLarge)
    );
    let long_line = |len: usize| {
        format!("{OK}X: {}\r\nContent-Length: 0\r\n\r\n", "a".repeat(len)).into_bytes()
    };
    assert!(read(&long_line(8000)).is_ok());
    assert_eq!(
        read(&long_line(MAX_HEADER_BYTES)),
        http(HttpError::HeadersTooLarge)
    );
    let never_ends = vec![b'a'; 10 * MAX_HEADER_BYTES];
    assert_eq!(read(&never_ends), http(HttpError::HeadersTooLarge));
    let status_never_ends = [b"HTTP/1.1 200 ".to_vec(), never_ends].concat();
    assert_eq!(read(&status_never_ends), http(HttpError::HeadersTooLarge));
}

#[test]
fn the_head_budget_is_shared_by_all_lines() {
    let line = format!("X: {}\r\n", "a".repeat(4000));
    let bytes = format!("{OK}{line}{line}{line}{line}{line}Content-Length: 0\r\n\r\n");
    assert_eq!(read(bytes.as_bytes()), http(HttpError::HeadersTooLarge));
}

#[test]
fn trailers_are_bounded() {
    let mut body = String::from("0\r\n");
    for _ in 0..=MAX_HEADER_LINES {
        body.push_str("X: 1\r\n");
    }
    body.push_str("\r\n");
    assert_eq!(read(&chunked(&body)), http(HttpError::HeadersTooLarge));
    let fat = format!("0\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEADER_BYTES));
    assert_eq!(read(&chunked(&fat)), http(HttpError::HeadersTooLarge));
    assert_eq!(
        read(&chunked("0\r\nX: 1\n\r\n")),
        http(HttpError::BadHeader)
    );
}

#[test]
fn a_head_that_fits_the_budget_is_read() {
    let line = format!("X: {}\r\n", "a".repeat(297));
    let bytes = format!("{OK}{}Content-Length: 0\r\n\r\n", line.repeat(40));
    assert!(read(bytes.as_bytes()).is_ok());
}

#[test]
fn the_trailer_budget_counts_the_line_ends() {
    let trailers = |count: usize| {
        let mut body = String::from("0\r\n");
        for _ in 0..count {
            body.push_str(&format!("X: {}\r\n", "a".repeat(269)));
        }
        body.push_str("\r\n");
        body
    };
    assert!(read(&chunked(&trailers(50))).is_ok());
    assert_eq!(
        read(&chunked(&trailers(60))),
        http(HttpError::HeadersTooLarge)
    );
}

#[test]
fn the_connection_closing_in_the_head_is_truncation() {
    assert_eq!(read(b""), http(HttpError::Truncated));
    assert_eq!(read(b"HTTP/1.1 200 OK\r\n"), http(HttpError::Truncated));
    assert_eq!(
        read(b"HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\n"),
        http(HttpError::Truncated)
    );
}

#[test]
fn a_reader_that_fails_gives_its_error() {
    struct Failing(std::io::ErrorKind);
    impl Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
    }
    assert_eq!(
        read_response(Failing(std::io::ErrorKind::TimedOut)),
        Err(Error::Timeout)
    );
    assert_eq!(
        read_response(Failing(std::io::ErrorKind::WouldBlock)),
        Err(Error::Timeout)
    );
    assert_eq!(
        read_response(Failing(std::io::ErrorKind::ConnectionReset)),
        Err(Error::Io(std::io::ErrorKind::ConnectionReset))
    );
}
