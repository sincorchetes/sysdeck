//! `sysdeck-kiosk --keys`: the keys of the machine as the kiosk takes them, through the seat and
//! libinput, printed for a while. It is how the keyboard is tried on a machine before there is a loop
//! that uses it, and what a virtual machine types into.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};

use crate::describe::key_line;
use crate::keys::{self, Chords};
use crate::libinput::Input;
use crate::session::Session;
use crate::step::during;

/// How long the seat has to give the console before the run is given up.
const SEAT_WAIT: Duration = Duration::from_secs(3);

/// Where the devices of input are.
const INPUT: &str = "/dev/input";

pub fn run(limit: Duration) -> Result<(), String> {
    let session = Session::open()
        .map_err(during("open the seat"))
        .map_err(|e| e.to_string())?;
    let session = Rc::new(RefCell::new(session));
    session
        .borrow_mut()
        .wait_enabled(SEAT_WAIT)
        .map_err(during("wait for the console"))
        .map_err(|e| e.to_string())?;
    let mut input = Input::new(Rc::clone(&session));
    let nodes = keys::event_nodes(Path::new(INPUT))
        .map_err(during("list the devices of input"))
        .map_err(|e| format!("{INPUT}: {e}"))?;
    let mut taken: usize = 0;
    for node in &nodes {
        match input.add(node) {
            Ok(()) => taken = taken.saturating_add(1),
            Err(error) => println!("skipped      {}: {error}", node.display()),
        }
    }
    println!("devices      {taken} of {}", nodes.len());
    let mut chords = Chords::default();
    let now = Instant::now();
    let end = now.checked_add(limit).unwrap_or(now);
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        wait(&session, &input, left)?;
        // The seat is borrowed only here, and not while libinput works: it opens devices through it.
        let changes = session
            .try_borrow_mut()
            .map_err(|_| "the seat is in use".to_owned())?
            .dispatch()
            .map_err(during("read the seat"))
            .map_err(|e| e.to_string())?;
        for change in changes {
            println!("seat         {change:?}");
        }
        let keys = input
            .dispatch()
            .map_err(during("read the keys"))
            .map_err(|e| e.to_string())?;
        for key in keys {
            println!("{}", key_line(chords.feed(key)));
        }
    }
}

/// Waits for up to `left` for the seat or the keys to have something to say.
fn wait(session: &Rc<RefCell<Session>>, input: &Input, left: Duration) -> Result<(), String> {
    let timeout = Timespec {
        tv_sec: i64::try_from(left.as_secs()).unwrap_or(0),
        tv_nsec: i64::from(left.subsec_nanos()),
    };
    let mut seat = session
        .try_borrow_mut()
        .map_err(|_| "the seat is in use".to_owned())?;
    let seat_fd = seat
        .fd()
        .map_err(during("watch the seat"))
        .map_err(|e| e.to_string())?;
    let input_fd = input.fd();
    let mut fds = [
        PollFd::new(&seat_fd, PollFlags::IN),
        PollFd::new(&input_fd, PollFlags::IN),
    ];
    poll(&mut fds, Some(&timeout))
        .map(|_| ())
        .map_err(std::io::Error::from)
        .map_err(during("wait for the keys"))
        .map_err(|e| e.to_string())
}
