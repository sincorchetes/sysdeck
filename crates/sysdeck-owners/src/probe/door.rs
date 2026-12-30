//! The service's side of the look of the door: what the probe says of a process that comes to it.

use std::os::fd::{BorrowedFd, OwnedFd};
use std::sync::PoisonError;

use super::{Probe, give_up};
use crate::{Denied, channel, channel::Received, door_wire, looks::Look};

impl Probe {
    /// What the door is told of the process that `pidfd` holds, which is `pid`. A probe that is
    /// gone or that fails tells nobody to come in.
    pub fn look_at_the_door(&self, pid: u32, pidfd: BorrowedFd<'_>) -> Result<Look, Denied> {
        let mut live = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((channel, _)) = live.as_ref() else {
            return Err(Denied::Unknown);
        };
        match ask(channel, pid, pidfd) {
            Ok(look) => look,
            Err(why) => {
                eprintln!("sysdeck-owners: the probe is gone ({why}): nobody comes in at the door");
                give_up(&mut live);
                self.renew(&mut live);
                Err(Denied::Unknown)
            }
        }
    }
}

fn ask(
    channel: &OwnedFd,
    pid: u32,
    pidfd: BorrowedFd<'_>,
) -> Result<Result<Look, Denied>, &'static str> {
    channel::send(channel, &door_wire::request(pid), Some(pidfd))
        .map_err(|_| "it cannot be written to")?;
    // One byte more than the reply, so that a longer one is seen as one.
    let mut buffer = [0u8; 2];
    match channel::receive(channel, &mut buffer) {
        Ok(Received::Message { len, fd: None }) => {
            door_wire::look_of(&buffer[..len]).ok_or("it said what it should not")
        }
        Ok(Received::Message { .. } | Received::Refused) => Err("it said what it should not"),
        Ok(Received::Closed) => Err("it closed the channel"),
        Err(_) => Err("it did not answer in time"),
    }
}
