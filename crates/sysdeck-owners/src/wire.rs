//! The two frames of the private channel to the probe, and nothing else. A request is the pid of
//! the program to tell (the descriptor of the process travels with it, see `channel`); a reply is
//! the verdict and, for a program that is refused, the path it runs. Both are bounded, and what
//! does not fit is not a frame.

use crate::Denied;

/// What starts a request: the name of the protocol and its version.
const MAGIC: [u8; 4] = *b"SDO1";
/// A request is exactly this long: the magic and the pid.
pub const REQUEST_LEN: usize = 8;
/// The longest path that a reply carries (`PATH_MAX`).
pub const MOST_PATH: usize = 4096;
/// The longest reply: the verdict and a path.
pub const REPLY_MOST: usize = 1 + MOST_PATH;
/// The longest path that the caller keeps and shows.
const SHOWN_MOST: usize = 512;

const FINE: u8 = 0;
const NOT_OWNER: u8 = 1;
const UNKNOWN: u8 = 2;

pub fn request(pid: u32) -> [u8; REQUEST_LEN] {
    let mut frame = [0; REQUEST_LEN];
    frame[..4].copy_from_slice(&MAGIC);
    frame[4..].copy_from_slice(&pid.to_le_bytes());
    frame
}

/// What a request asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Whether the process is one of the owners.
    Owner,
    /// Which program the process runs, whoever it is.
    Program,
    /// Whether the process may come in at the door of a service (`door_wire`).
    Door,
}

/// The kind and the pid of a request, or nothing if the bytes are not exactly a request.
pub fn kind_of(frame: &[u8]) -> Option<(Kind, u32)> {
    let frame: &[u8; REQUEST_LEN] = frame.try_into().ok()?;
    let kind = if frame[..4] == MAGIC {
        Kind::Owner
    } else if frame[..4] == crate::program_wire::MAGIC {
        Kind::Program
    } else if frame[..4] == crate::door_wire::MAGIC {
        Kind::Door
    } else {
        return None;
    };
    let pid = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]);
    Some((kind, pid))
}

pub fn reply(verdict: &Result<(), Denied>) -> Vec<u8> {
    match verdict {
        Ok(()) => vec![FINE],
        Err(Denied::Unknown | Denied::AtTheDoor) => vec![UNKNOWN],
        Err(Denied::NotOwner(path)) => {
            let mut frame = vec![NOT_OWNER];
            frame.extend_from_slice(cut(path, MOST_PATH).as_bytes());
            frame
        }
    }
}

/// The verdict of a reply, or nothing if the bytes are not exactly a reply. The path of a refused
/// program is cut and its control characters are taken out: it is a file name that a stranger
/// chose, and it goes into messages and the journal.
pub fn verdict_of(frame: &[u8]) -> Option<Result<(), Denied>> {
    match frame {
        [FINE] => Some(Ok(())),
        [UNKNOWN] => Some(Err(Denied::Unknown)),
        [NOT_OWNER, path @ ..] if path.len() <= MOST_PATH => {
            let path = std::str::from_utf8(path).ok()?;
            let clean: String = path
                .chars()
                .map(|c| if c.is_control() { '?' } else { c })
                .collect();
            Some(Err(Denied::NotOwner(cut(&clean, SHOWN_MOST).to_owned())))
        }
        _ => None,
    }
}

/// `text` cut to at most `most` bytes, at a character.
fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pid of a request of the first kind.
    fn pid_of(frame: &[u8]) -> Option<u32> {
        kind_of(frame).and_then(|(kind, pid)| (kind == Kind::Owner).then_some(pid))
    }

    #[test]
    fn a_request_carries_its_pid_and_only_that() {
        assert_eq!(pid_of(&request(4242)), Some(4242));
        assert_eq!(pid_of(&request(u32::MAX)), Some(u32::MAX));
    }

    #[test]
    fn what_is_not_exactly_a_request_is_none() {
        let good = request(7);
        assert_eq!(pid_of(&good[..7]), None);
        assert_eq!(pid_of(&[]), None);
        let mut longer = good.to_vec();
        longer.push(0);
        assert_eq!(pid_of(&longer), None);
        let mut other = good;
        other[0] = b'X';
        assert_eq!(pid_of(&other), None);
        other = good;
        other[3] = b'2';
        assert_eq!(pid_of(&other), None);
    }

    #[test]
    fn every_verdict_goes_through_a_reply() {
        for verdict in [
            Ok(()),
            Err(Denied::Unknown),
            Err(Denied::NotOwner("/usr/bin/evil".into())),
        ] {
            assert_eq!(verdict_of(&reply(&verdict)), Some(verdict));
        }
    }

    #[test]
    fn what_is_not_exactly_a_reply_is_none() {
        assert_eq!(verdict_of(&[]), None);
        assert_eq!(verdict_of(&[3]), None);
        assert_eq!(verdict_of(&[FINE, b'x']), None);
        assert_eq!(verdict_of(&[UNKNOWN, b'x']), None);
        assert_eq!(verdict_of(&[NOT_OWNER, 0xff, 0xfe]), None);
        let mut too_long = vec![NOT_OWNER];
        too_long.resize(1 + MOST_PATH + 1, b'a');
        assert_eq!(verdict_of(&too_long), None);
    }

    #[test]
    fn the_longest_path_still_fits() {
        let mut frame = vec![NOT_OWNER];
        frame.resize(REPLY_MOST, b'a');
        assert!(verdict_of(&frame).is_some());
    }

    #[test]
    fn a_path_is_cut_and_its_control_characters_are_taken_out() {
        let long = "a".repeat(2000);
        let Some(Err(Denied::NotOwner(shown))) = verdict_of(&reply(&Err(Denied::NotOwner(long))))
        else {
            panic!("a refusal");
        };
        assert_eq!(shown.len(), SHOWN_MOST);
        let nasty = Err(Denied::NotOwner("/bin/a\nb\u{1b}[31mc".into()));
        assert_eq!(
            verdict_of(&reply(&nasty)),
            Some(Err(Denied::NotOwner("/bin/a?b?[31mc".into())))
        );
    }

    #[test]
    fn a_path_that_is_too_long_is_cut_at_a_character_when_it_is_sent() {
        let path = "é".repeat(MOST_PATH);
        let frame = reply(&Err(Denied::NotOwner(path)));
        assert!(frame.len() <= REPLY_MOST);
        assert!(std::str::from_utf8(&frame[1..]).is_ok());
    }

    #[test]
    fn a_cut_that_falls_inside_a_character_goes_back_to_where_it_starts() {
        // 4096 is not a multiple of 3, so the limit is in the middle of a character.
        let frame = reply(&Err(Denied::NotOwner("€".repeat(MOST_PATH))));
        assert_eq!(frame.len(), 1 + 3 * (MOST_PATH / 3));
        assert_eq!(cut("€€€", 4), "€");
        assert_eq!(cut("€€€", 2), "");
    }
}
