//! The frames of the question "which program is this process", next to the ones of "is it an
//! owner" (`wire`): the same channel, another magic. A request is the pid, as the other; a reply is
//! the hash (32 bytes) and the path of the file, or one byte that says why not. Bounded, and what
//! does not fit is not a frame: a path with a control character or that is not text is refused,
//! since it goes into the question that the user is asked.

use crate::programs::{MOST_PATH, Program, Unidentified, kept_path};

/// What starts a request of this kind: the name of the protocol and its version.
pub const MAGIC: [u8; 4] = *b"SDP1";
/// The longest reply: the verdict, the hash and a path.
pub const REPLY_MOST: usize = 1 + 32 + MOST_PATH;

const PROGRAM: u8 = 3;
const GONE: u8 = 4;
const UNREADABLE: u8 = 5;

pub fn request(pid: u32) -> [u8; crate::wire::REQUEST_LEN] {
    let mut frame = [0; crate::wire::REQUEST_LEN];
    frame[..4].copy_from_slice(&MAGIC);
    frame[4..].copy_from_slice(&pid.to_le_bytes());
    frame
}

pub fn reply(answer: &Result<Program, Unidentified>) -> Vec<u8> {
    match answer {
        Ok(program) => {
            let mut frame = vec![PROGRAM];
            frame.extend_from_slice(&program.hash);
            frame.extend_from_slice(program.exe.as_bytes());
            frame
        }
        Err(Unidentified::Gone) => vec![GONE],
        Err(Unidentified::Unreadable) => vec![UNREADABLE],
    }
}

/// The answer of a reply, or nothing if the bytes are not exactly a reply.
pub fn answer_of(frame: &[u8]) -> Option<Result<Program, Unidentified>> {
    match frame {
        [GONE] => Some(Err(Unidentified::Gone)),
        [UNREADABLE] => Some(Err(Unidentified::Unreadable)),
        [PROGRAM, rest @ ..] if rest.len() > 32 => {
            let (hash, path) = rest.split_at(32);
            let exe = kept_path(std::path::Path::new(std::str::from_utf8(path).ok()?)).ok()?;
            Some(Ok(Program {
                exe,
                hash: hash.try_into().ok()?,
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(path: &str) -> Program {
        Program {
            exe: path.to_owned(),
            hash: [7; 32],
        }
    }

    #[test]
    fn every_answer_goes_through_a_reply() {
        for answer in [
            Ok(program("/usr/bin/secret-tool")),
            Err(Unidentified::Gone),
            Err(Unidentified::Unreadable),
        ] {
            assert_eq!(answer_of(&reply(&answer)), Some(answer));
        }
    }

    #[test]
    fn a_request_carries_its_pid_and_the_other_magic() {
        let frame = request(4242);
        assert_eq!(frame[..4], MAGIC);
        assert_ne!(frame, crate::wire::request(4242));
        assert_eq!(
            crate::wire::kind_of(&frame),
            Some((crate::wire::Kind::Program, 4242))
        );
    }

    #[test]
    fn what_is_not_exactly_a_reply_is_none() {
        assert_eq!(answer_of(&[]), None);
        assert_eq!(answer_of(&[6]), None);
        assert_eq!(answer_of(&[GONE, 0]), None);
        assert_eq!(answer_of(&[UNREADABLE, 0]), None);
        // The hash and nothing of a path.
        assert_eq!(answer_of(&[vec![PROGRAM], vec![1; 32]].concat()), None);
        assert_eq!(answer_of(&[vec![PROGRAM], vec![1; 10]].concat()), None);
    }

    #[test]
    fn a_path_that_is_not_text_or_has_a_control_character_or_is_too_long_is_none() {
        let with = |path: &[u8]| [vec![PROGRAM], vec![1; 32], path.to_vec()].concat();
        assert!(answer_of(&with(b"/bin/ok")).is_some());
        assert_eq!(answer_of(&with(b"/bin/a\nb")), None);
        assert_eq!(answer_of(&with(b"/bin/\x1b[31m")), None);
        assert_eq!(answer_of(&with(&[b'/', 0xff, 0xfe])), None);
        let long = format!("/{}", "a".repeat(MOST_PATH));
        assert_eq!(answer_of(&with(long.as_bytes())), None);
        let longest = format!("/{}", "a".repeat(MOST_PATH - 1));
        assert!(answer_of(&with(longest.as_bytes())).is_some());
    }
}
