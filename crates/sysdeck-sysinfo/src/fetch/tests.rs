use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};

use super::*;

/// A server of this machine that answers whatever it is asked with `answer`, once.
fn serve(answer: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/releases.json", listener.local_addr().unwrap());
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0_u8; 2048];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(&answer);
        }
    });
    url
}

fn response(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let mut bytes = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
        body.len()
    )
    .into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

#[test]
fn a_good_answer_is_its_body() {
    let url = serve(response("200 OK", "", br#"{"releases": []}"#));
    assert_eq!(Http::local(url).get().unwrap(), r#"{"releases": []}"#);
}

#[test]
fn an_answer_that_is_not_a_200_is_an_error() {
    let url = serve(response("503 Service Unavailable", "", b"busy"));
    assert!(Http::local(url).get().is_err());
}

#[test]
fn a_redirect_is_not_followed() {
    let url = serve(response(
        "302 Found",
        "Location: http://127.0.0.1:1/x\r\n",
        b"",
    ));
    assert!(Http::local(url).get().is_err());
}

#[test]
fn a_body_over_the_limit_is_refused_and_not_read_whole() {
    let big = vec![b'x'; 300 * 1024];
    let url = serve(response("200 OK", "", &big));
    assert!(Http::local(url).get().is_err());
}

#[test]
fn only_https_is_spoken_to_the_real_address() {
    let http = Http {
        url: "http://www.kernel.org/releases.json".into(),
        https_only: true,
    };
    let error = http.get().unwrap_err();
    assert!(error.contains("https"), "{error}");
    assert!(KERNEL_ORG.starts_with("https://www.kernel.org/"));
}

#[test]
fn nothing_listens_there_so_it_fails_quickly_and_says_so() {
    let url = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}/", listener.local_addr().unwrap())
    };
    assert!(Http::local(url).get().is_err());
}
