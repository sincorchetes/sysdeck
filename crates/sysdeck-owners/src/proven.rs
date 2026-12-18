//! The connections that were told to be owners once, so that an owner that then makes its memory
//! private is not lost.
//!
//! A process that is not dumpable (`PR_SET_DUMPABLE 0`, which the programs that hold a password
//! do) has no readable `/proc/<pid>/exe` for anybody but root. Such a program connects while it
//! is still dumpable, is told, and only then makes its memory private. Afterwards its file
//! cannot be read, and that is not a reason to forget what was found: a connection that was an
//! owner stays one **while the file cannot be read**. If the file can be read again (the process
//! executed something else, which is dumpable again), the answer is the one of the file, so a
//! stranger that took over the connection by `exec` is refused. The names of a bus are never
//! reused, so a name cannot become somebody else's.

use std::{
    collections::HashSet,
    sync::{Mutex, PoisonError},
};

use crate::Denied;

/// The most connections that are kept. Past it all are forgotten, which only costs a program
/// that is not dumpable its place: a program that can be read is told again.
const MOST: usize = 256;

#[derive(Default)]
pub struct Proven(Mutex<HashSet<String>>);

impl Proven {
    /// What to say of `sender` after the probe said `verdict`. `probe_is_gone` is a probe that
    /// cannot tell anybody: nobody is let in on what was found before.
    pub fn settle(
        &self,
        sender: &str,
        verdict: Result<(), Denied>,
        probe_is_gone: bool,
    ) -> Result<(), Denied> {
        let mut proven = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match verdict {
            Ok(()) => {
                if proven.len() >= MOST {
                    proven.clear();
                }
                proven.insert(sender.to_owned());
                Ok(())
            }
            Err(Denied::Unknown) if !probe_is_gone && proven.contains(sender) => Ok(()),
            Err(Denied::NotOwner(path)) => {
                proven.remove(sender);
                Err(Denied::NotOwner(path))
            }
            Err(Denied::Unknown) => Err(Denied::Unknown),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn not_owner() -> Result<(), Denied> {
        Err(Denied::NotOwner("/bin/x".into()))
    }

    #[test]
    fn a_connection_that_was_told_stays_one_while_it_cannot_be_read() {
        let proven = Proven::default();
        assert_eq!(proven.settle(":1.5", Ok(()), false), Ok(()));
        assert_eq!(proven.settle(":1.5", Err(Denied::Unknown), false), Ok(()));
    }

    #[test]
    fn a_connection_that_was_never_told_is_not_let_in_for_not_being_read() {
        let proven = Proven::default();
        assert_eq!(
            proven.settle(":1.5", Err(Denied::Unknown), false),
            Err(Denied::Unknown)
        );
        proven.settle(":1.6", Ok(()), false).unwrap();
        assert_eq!(
            proven.settle(":1.5", Err(Denied::Unknown), false),
            Err(Denied::Unknown)
        );
    }

    #[test]
    fn a_connection_whose_file_can_be_read_again_and_is_not_an_owner_is_forgotten() {
        let proven = Proven::default();
        proven.settle(":1.5", Ok(()), false).unwrap();
        assert!(proven.settle(":1.5", not_owner(), false).is_err());
        assert_eq!(
            proven.settle(":1.5", Err(Denied::Unknown), false),
            Err(Denied::Unknown)
        );
    }

    #[test]
    fn nobody_is_let_in_on_what_was_found_before_if_the_probe_is_gone() {
        let proven = Proven::default();
        proven.settle(":1.5", Ok(()), false).unwrap();
        assert_eq!(
            proven.settle(":1.5", Err(Denied::Unknown), true),
            Err(Denied::Unknown)
        );
    }

    #[test]
    fn nothing_is_forgotten_until_the_bound_is_reached() {
        let proven = Proven::default();
        for n in 0..MOST {
            proven.settle(&format!(":1.{n}"), Ok(()), false).unwrap();
        }
        assert_eq!(proven.0.lock().unwrap().len(), MOST);
        assert_eq!(
            proven.settle(":1.0", Err(Denied::Unknown), false),
            Ok(()),
            "the first is still there"
        );
    }

    #[test]
    fn what_is_kept_is_bounded() {
        let proven = Proven::default();
        for n in 0..=MOST {
            proven.settle(&format!(":1.{n}"), Ok(()), false).unwrap();
        }
        let kept = proven.0.lock().unwrap().len();
        assert!((1..=MOST).contains(&kept), "{kept}");
        // The first ones went; the last is there.
        assert_eq!(
            proven.settle(":1.0", Err(Denied::Unknown), false),
            Err(Denied::Unknown)
        );
        assert_eq!(
            proven.settle(&format!(":1.{MOST}"), Err(Denied::Unknown), false),
            Ok(())
        );
    }
}
