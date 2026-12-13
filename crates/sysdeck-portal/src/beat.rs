//! A beat on the connection of the compositor. Several threads read from it, each with its own
//! queue, and what one reads for another is only seen by the other when it next wakes: one
//! that waits for an answer that was already read by someone else would wait until the
//! compositor says something else. A question every so often makes sure it does.

use std::thread;
use std::time::Duration;

use wayland_client::protocol::wl_callback::WlCallback;
use wayland_client::{Connection, Dispatch, QueueHandle};

const EVERY: Duration = Duration::from_millis(50);

struct Beat;

impl Dispatch<WlCallback, ()> for Beat {
    fn event(
        _: &mut Self,
        _: &WlCallback,
        _: <WlCallback as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Starts the beat, which goes on as long as the program does.
pub fn start(connection: &Connection) {
    let connection = connection.clone();
    thread::spawn(move || {
        let mut queue = connection.new_event_queue::<Beat>();
        let handle = queue.handle();
        loop {
            connection.display().sync(&handle, ());
            if connection.flush().is_err() || queue.dispatch_pending(&mut Beat).is_err() {
                return;
            }
            thread::sleep(EVERY);
        }
    });
}
