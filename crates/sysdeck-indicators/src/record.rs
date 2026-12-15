//! The recording indicator: whether the recorder of the compositor is recording, which it says
//! in the folder of the session (`sysdeck_monitors::record`). It is only there under the
//! compositor, which is what makes that folder.

use std::time::Duration;

use sysdeck_monitors::{Folders, Watch, record};
use tokio::sync::mpsc;

use crate::{
    state::{Record, State},
    watcher::Server,
};

/// How often a thread that waits for the folder looks whether it is still wanted. A change of
/// the folder wakes it at once; this only bounds how long a thread nobody listens to stays,
/// so it is long: each look is a wake-up of the bar for nothing.
const LOOK: Duration = Duration::from_secs(30);

/// What the bar shows of a recording that began at `since`, if one is going on.
pub fn state_of(since: Option<u64>) -> State {
    State::Record(if since.is_some() {
        Record::Recording
    } else {
        Record::Idle
    })
}

fn folders() -> Option<Folders> {
    Folders::of_session()
}

fn read() -> Option<State> {
    let folders = folders()?;
    Some(state_of(record::active_since(&folders)))
}

fn follow(events: &mpsc::Sender<()>) {
    let Some(watch) = folders().and_then(|folders| Watch::of(&folders).ok()) else {
        return;
    };
    while !events.is_closed() {
        if watch.wait(LOOK) {
            // A full queue already has a reading coming.
            let _ = events.try_send(());
        }
    }
}

/// The folder of the session of the compositor.
pub const COMPOSITOR: Server = Server { read, follow };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_recording_when_the_recorder_said_since_when() {
        assert_eq!(
            state_of(Some(1_700_000_000)),
            State::Record(Record::Recording)
        );
        assert_eq!(state_of(Some(0)), State::Record(Record::Recording));
        assert_eq!(state_of(None), State::Record(Record::Idle));
    }
}
