//! The login screen against a greetd that is a program on the other end of a Unix socket, as
//! the real one is: what crosses it is the bytes of the protocol, not our own types.

use std::{
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    thread,
    time::Duration,
};

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};
use sysdeck_entry::catalog::Session;
use sysdeck_greeter::{ipc::Socket, run::run, screen::Screen};

/// Connected sockets that give up waiting: a break in the framing leaves both ends waiting
/// for the other, and that must fail the test and not hang it.
fn pair() -> (UnixStream, UnixStream) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    for stream in [&ours, &theirs] {
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
    }
    (ours, theirs)
}

/// Reads one request of the protocol.
fn read_request(stream: &mut UnixStream) -> io::Result<Value> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let mut body = vec![0; u32::from_ne_bytes(length) as usize];
    stream.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(io::Error::other)
}

fn reply(stream: &mut UnixStream, message: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(message)?;
    stream.write_all(&(body.len() as u32).to_ne_bytes())?;
    stream.write_all(&body)
}

/// A greetd that lets `ana` in with the password `secret`, and returns what it was asked.
fn greetd(mut stream: UnixStream) -> thread::JoinHandle<Vec<Value>> {
    thread::spawn(move || {
        let mut asked = vec![];
        while let Ok(request) = read_request(&mut stream) {
            let answer = match request["type"].as_str() {
                Some("create_session") => json!({
                    "type": "auth_message",
                    "auth_message_type": "secret",
                    "auth_message": "Password:",
                }),
                _ => json!({ "type": "success" }),
            };
            asked.push(request);
            if reply(&mut stream, &answer).is_err() {
                break;
            }
        }
        asked
    })
}

fn keys(text: &str) -> Vec<Event> {
    let mut events: Vec<Event> = text
        .chars()
        .map(|c| match c {
            '\n' => KeyCode::Enter,
            c => KeyCode::Char(c),
        })
        .map(|code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE)))
        .collect();
    events.reverse();
    events
}

#[test]
fn a_login_is_what_greetd_sees_on_the_socket() {
    let (ours, theirs) = pair();
    let server = greetd(theirs);
    let session = Session {
        id: "niri".into(),
        name: "niri".into(),
        command: vec!["niri-session".into()],
        desktops: vec!["niri".into()],
    };
    let mut screen = Screen::new(Socket(ours), vec![session]);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut events = keys("ana\nsecret\n\n");
    run(&mut terminal, &mut screen, || {
        events.pop().ok_or_else(|| io::Error::other("out of keys"))
    })
    .unwrap();
    drop(screen);

    let asked = server.join().unwrap();
    let kinds: Vec<&str> = asked.iter().map(|r| r["type"].as_str().unwrap()).collect();
    assert_eq!(
        kinds,
        [
            "create_session",
            "post_auth_message_response",
            "start_session"
        ]
    );
    assert_eq!(asked[0]["username"], "ana");
    assert_eq!(asked[1]["response"], "secret");
    assert_eq!(asked[2]["cmd"], json!(["niri-session"]));
}

#[test]
fn a_greetd_that_hangs_up_ends_the_screen_with_the_login_started_over() {
    let (ours, theirs) = pair();
    drop(theirs);
    let mut screen = Screen::new(Socket(ours), vec![]);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut events = keys("ana\n");
    // The call fails, the screen says so and goes on: only the events running out ends it.
    let error = run(&mut terminal, &mut screen, || {
        events.pop().ok_or_else(|| io::Error::other("out of keys"))
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "out of keys");
    assert!(screen.lost());
}
