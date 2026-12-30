//! The frames of the look of the door (`looks::at_the_door`), next to the other two of the channel
//! to the probe: another magic and the pid, and a reply of one byte (the answers of `wire`, and
//! one for a process whose memory is private now).

use crate::{Denied, looks::Look, wire};

/// What starts a request of this kind.
pub const MAGIC: [u8; 4] = *b"SDD1";

const OWNER: u8 = 0;
const UNKNOWN: u8 = 2;
const PRIVATE: u8 = 6;

pub fn request(pid: u32) -> [u8; wire::REQUEST_LEN] {
    let mut frame = [0; wire::REQUEST_LEN];
    frame[..4].copy_from_slice(&MAGIC);
    frame[4..].copy_from_slice(&pid.to_le_bytes());
    frame
}

/// The reply: what the door is told says nothing of a refused program but that it is refused,
/// since the probe said why in its journal.
pub fn reply(look: &Result<Look, Denied>) -> [u8; 1] {
    match look {
        Ok(Look::Owner) => [OWNER],
        Ok(Look::Private) => [PRIVATE],
        Err(_) => [UNKNOWN],
    }
}

/// The look of a reply, or nothing if the bytes are not exactly one.
pub fn look_of(frame: &[u8]) -> Option<Result<Look, Denied>> {
    match frame {
        [OWNER] => Some(Ok(Look::Owner)),
        [PRIVATE] => Some(Ok(Look::Private)),
        [UNKNOWN] => Some(Err(Denied::Unknown)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_goes_through_a_reply() {
        for look in [Ok(Look::Owner), Ok(Look::Private), Err(Denied::Unknown)] {
            assert_eq!(look_of(&reply(&look)), Some(look));
        }
        assert_eq!(
            look_of(&reply(&Err(Denied::NotOwner("/x".into())))),
            Some(Err(Denied::Unknown))
        );
    }

    #[test]
    fn a_request_carries_its_pid_and_its_own_magic() {
        let frame = request(4242);
        assert_eq!(frame[..4], MAGIC);
        assert_eq!(wire::kind_of(&frame), Some((wire::Kind::Door, 4242)));
    }

    #[test]
    fn what_is_not_exactly_a_reply_is_none() {
        assert_eq!(look_of(&[]), None);
        assert_eq!(look_of(&[1]), None);
        assert_eq!(look_of(&[OWNER, 0]), None);
    }
}
