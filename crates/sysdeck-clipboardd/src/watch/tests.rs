//! What the watcher does with a selection, over a compositor of the test (`sysdeck_wayland::testing`)
//! that offers what the script says and gives what is asked of it. What a real compositor does
//! with a real program is tried on a session (`nix/tests/wm-session.nix` and the laptop).

use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use sysdeck_wayland::testing::data_control::{Offering, Script, Told, start};

use super::*;
use crate::history::{Content, Limits};

fn shared() -> Shared {
    Arc::new(Mutex::new(History::new(Limits::default())))
}

fn offering(types: &[&str], data: &[u8]) -> Offering {
    Offering {
        types: types.iter().map(|&mime| mime.to_owned()).collect(),
        data: data.to_vec(),
    }
}

/// Follows what `script` does until the compositor says it is finished; what was asked of it.
fn run(script: Script, history: &Shared) -> Vec<Told> {
    let (socket, told) = start(Script {
        finish: true,
        ..script
    });
    let connection = Connection::from_socket(socket).expect("a connection over the socket");
    follow_over(connection, history.clone()).expect("the watch ends when it is told to");
    // The compositor answers on a thread of its own: what it was asked is what comes before it
    // is quiet for a moment.
    let mut asked = Vec::new();
    while let Ok(one) = told.recv_timeout(Duration::from_millis(200)) {
        asked.push(one);
    }
    asked
}

/// Waits for the reading of an offer, which runs on a thread of its own.
fn wait_for(history: &Shared, enough: impl Fn(&History) -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if enough(&history.lock().expect("the history")) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn selected(offering: Offering) -> Script {
    Script {
        selection: Some(offering),
        ..Script::default()
    }
}

#[test]
fn a_text_that_was_copied_is_read_and_kept() {
    let history = shared();
    let told = run(
        selected(offering(&["text/plain", "image/gif"], b"copied text")),
        &history,
    );
    wait_for(&history, |history| history.len() == 1);
    let history = history.lock().expect("the history");
    let row = history.list(1).pop().expect("one entry");
    let Some(Content::Text(text)) = history.get(row.id) else {
        panic!("a text was kept");
    };
    assert_eq!(text.as_str(), "copied text");
    assert!(
        told.contains(&Told::Received("text/plain".to_owned())),
        "{told:?}"
    );
}

#[test]
fn the_secret_of_a_password_manager_is_not_asked_for() {
    let history = shared();
    let told = run(
        selected(offering(&["text/plain", choose::SECRET_HINT], b"secret")),
        &history,
    );
    assert!(history.lock().expect("the history").is_empty());
    assert!(
        !told.iter().any(|told| matches!(told, Told::Received(_))),
        "{told:?}"
    );
}

#[test]
fn what_is_not_text_or_an_image_is_not_asked_for() {
    let history = shared();
    let told = run(selected(offering(&["application/x-thing"], b"x")), &history);
    assert!(history.lock().expect("the history").is_empty());
    assert!(
        !told.iter().any(|told| matches!(told, Told::Received(_))),
        "{told:?}"
    );
}

#[test]
fn a_paused_history_asks_for_nothing() {
    let history = shared();
    history.lock().expect("the history").set_paused(true);
    let told = run(selected(offering(&["text/plain"], b"x")), &history);
    assert!(history.lock().expect("the history").is_empty());
    assert!(
        !told.iter().any(|told| matches!(told, Told::Received(_))),
        "{told:?}"
    );
}

#[test]
fn the_primary_selection_is_neither_asked_for_nor_kept() {
    let history = shared();
    let script = Script {
        primary: Some(offering(&["text/plain"], b"middle")),
        ..Script::default()
    };
    let told = run(script, &history);
    assert!(history.lock().expect("the history").is_empty());
    assert!(
        !told.iter().any(|told| matches!(told, Told::Received(_))),
        "{told:?}"
    );
    // The offer is let go, not kept.
    assert!(told.contains(&Told::OfferDestroyed), "{told:?}");
}

#[test]
fn a_selection_nobody_owns_changes_nothing() {
    let history = shared();
    let told = run(Script::default(), &history);
    assert!(history.lock().expect("the history").is_empty());
    assert!(
        !told.iter().any(|told| matches!(told, Told::Received(_))),
        "{told:?}"
    );
}

#[test]
fn the_offer_that_was_not_read_is_let_go() {
    let history = shared();
    let told = run(selected(offering(&["application/x-thing"], b"x")), &history);
    assert!(told.contains(&Told::OfferDestroyed), "{told:?}");
}

#[test]
fn a_compositor_that_cannot_be_reached_is_an_error_and_not_a_panic() {
    let (ours, theirs) = UnixStream::pair().expect("a pair of sockets");
    drop(theirs);
    let connection = Connection::from_socket(ours).expect("a connection over the socket");
    assert!(follow_over(connection, shared()).is_err());
}
