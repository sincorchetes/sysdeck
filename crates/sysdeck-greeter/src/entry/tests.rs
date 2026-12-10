use std::{cell::RefCell, collections::VecDeque, io::Cursor, rc::Rc};

use sysdeck_entry::protocol::Reason;

use super::*;

/// What the greeter wrote, over every connection.
type Written = Rc<RefCell<Vec<u8>>>;

struct Link {
    manager: Cursor<Vec<u8>>,
    written: Written,
}

impl Read for Link {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.manager.read(buffer)
    }
}

impl Write for Link {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written.borrow_mut().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn welcome() -> Vec<Event> {
    let sway = SessionInfo {
        id: "sway".into(),
        name: "Sway".into(),
    };
    vec![
        Event::Hello { version: VERSION },
        Event::Sessions(vec![sway]),
    ]
}

/// A manager that says these things, one list for each connection, and then hangs up.
fn manager(connections: Vec<Vec<Event>>) -> (impl FnMut() -> io::Result<Link>, Written) {
    let written = Written::default();
    let copy = Rc::clone(&written);
    let mut connections: VecDeque<_> = connections.into();
    let connect = move || {
        let events = connections
            .pop_front()
            .ok_or(io::ErrorKind::ConnectionRefused)?;
        let mut bytes = vec![];
        for event in events {
            event.write(&mut bytes).unwrap();
        }
        Ok(Link {
            manager: Cursor::new(bytes),
            written: Rc::clone(&copy),
        })
    };
    (connect, written)
}

/// The requests as text, without the hello and the list of each connection.
fn asked(written: &Written) -> Vec<String> {
    let written = written.borrow();
    let mut rest = written.as_slice();
    let mut asked = vec![];
    while !rest.is_empty() {
        match Request::read(&mut rest).unwrap() {
            Request::Hello { .. } | Request::ListSessions => {}
            Request::Answer(Some(secret)) => asked.push(format!(
                "answer {}",
                String::from_utf8_lossy(secret.as_bytes())
            )),
            other => asked.push(format!("{other:?}")),
        }
    }
    asked
}

fn then(more: &[Event]) -> Vec<Event> {
    let mut events = welcome();
    events.extend_from_slice(more);
    events
}

#[test]
fn the_sessions_are_the_ones_the_manager_says() {
    let (connect, _) = manager(vec![welcome()]);

    let sessions = Entry::new(connect).unwrap().sessions();

    assert_eq!(sessions.len(), 1);
    assert_eq!(
        (sessions[0].id.as_str(), sessions[0].name.as_str()),
        ("sway", "Sway")
    );
    assert!(sessions[0].command.is_empty());
}

#[test]
fn each_event_is_a_reply_and_a_session_is_started_by_its_id() {
    let (connect, written) = manager(vec![then(&[
        Event::Notice {
            error: true,
            text: "careful".into(),
        },
        Event::Prompt {
            secret: true,
            text: "Password: ".into(),
        },
        Event::Ready,
        Event::Started,
        Event::Rejected,
        Event::Failed(Reason::AccountExpired),
    ])]);
    let mut entry = Entry::new(connect).unwrap();
    let session = entry.sessions().remove(0);

    assert_eq!(
        entry.begin("ana").unwrap(),
        Reply::Tell {
            text: "careful".into(),
            error: true
        }
    );
    assert_eq!(
        entry.answer(None).unwrap(),
        Reply::Ask {
            prompt: "Password: ".into(),
            secret: true
        }
    );
    assert_eq!(entry.answer(Some("pw")).unwrap(), Reply::Ready);
    assert_eq!(entry.start(&session).unwrap(), Reply::Started);
    assert_eq!(entry.answer(None).unwrap(), Reply::Rejected);
    assert_eq!(
        entry.answer(None).unwrap(),
        Reply::Failed(Failure::Reason(Reason::AccountExpired))
    );
    entry.cancel();
    assert_eq!(
        asked(&written)[..4],
        [
            "Begin { user: \"ana\" }",
            "Answer(None)",
            "answer pw",
            "Start { session: \"sway\" }"
        ]
    );
    assert_eq!(asked(&written).last().unwrap(), "Cancel");
}

#[test]
fn a_connection_that_the_manager_closed_is_opened_again_to_begin() {
    let (connect, written) = manager(vec![welcome(), then(&[Event::Ready])]);
    let mut entry = Entry::new(connect).unwrap();

    assert_eq!(entry.begin("ana").unwrap(), Reply::Ready);
    assert_eq!(asked(&written).len(), 2, "sent on the old one and again");
}

#[test]
fn an_answer_is_never_sent_again_and_a_dead_link_is_not_used() {
    let (connect, written) = manager(vec![welcome(), welcome()]);
    let mut entry = Entry::new(connect).unwrap();

    assert!(entry.answer(Some("pw")).is_err());
    assert!(entry.answer(Some("pw")).is_err());

    assert_eq!(asked(&written), ["answer pw"]);
}

#[test]
fn an_answer_longer_than_pam_takes_is_refused_and_not_sent() {
    let (connect, written) = manager(vec![welcome()]);
    let mut entry = Entry::new(connect).unwrap();

    let reply = entry.answer(Some(&"p".repeat(513))).unwrap();

    assert_eq!(reply, Reply::Rejected);
    assert!(asked(&written).is_empty());
}

#[test]
fn a_manager_that_greets_wrong_is_not_talked_to() {
    for events in [
        vec![Event::Ready],
        vec![Event::Hello { version: 9 }],
        vec![Event::Hello { version: VERSION }, Event::Ready],
    ] {
        let (connect, _) = manager(vec![events]);

        assert!(Entry::new(connect).is_err());
    }
    // And an event that only greets is not a reply to a login.
    let (connect, _) = manager(vec![then(&[Event::Hello { version: VERSION }])]);
    let mut entry = Entry::new(connect).unwrap();
    assert!(entry.answer(None).is_err());
}
