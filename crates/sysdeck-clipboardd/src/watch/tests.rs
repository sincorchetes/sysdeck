//! What the handler of the device does with what the toolkit hands over, over a connection that
//! nobody answers. What it does with an offer needs a compositor, since an offer cannot be made
//! without one: that is tried on a real session.

use std::os::unix::net::UnixStream;

use sysdeck_client_toolkit::reexports::client::EventQueue;

use super::*;
use crate::history::Limits;

/// A watcher over a socket with nobody on the other end, and the queue its handle comes from.
fn watcher() -> (Watch, EventQueue<Watch>) {
    let (ours, _theirs) = UnixStream::pair().expect("a pair of sockets");
    let connection = Connection::from_socket(ours).expect("a connection over the socket");
    let queue = connection.new_event_queue::<Watch>();
    let watch = Watch {
        connection,
        history: Arc::new(Mutex::new(History::new(Limits::default()))),
        reading: Arc::new(AtomicUsize::new(0)),
        finished: false,
    };
    (watch, queue)
}

#[test]
fn the_device_being_taken_away_ends_the_watch() {
    let (mut watch, queue) = watcher();
    assert!(!watch.finished);
    let connection = watch.connection.clone();
    DataControlDeviceHandler::finished(&mut watch, &connection, &queue.handle());
    assert!(watch.finished);
}

#[test]
fn a_selection_nobody_owns_changes_nothing() {
    let (mut watch, queue) = watcher();
    let connection = watch.connection.clone();
    DataControlDeviceHandler::selection(&mut watch, &connection, &queue.handle(), None);
    DataControlDeviceHandler::primary_selection(&mut watch, &connection, &queue.handle(), None);
    assert!(!watch.finished);
    assert_eq!(watch.history.lock().expect("the history").len(), 0);
    assert_eq!(watch.reading.load(Ordering::SeqCst), 0);
}
