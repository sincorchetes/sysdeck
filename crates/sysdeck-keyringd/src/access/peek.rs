//! What a program may already do, asked of nobody: for what an item says of itself, which goes only
//! to a program that may read it (IMP-05 of 2026-12-30). A property is read by anyone and must never
//! ask the user nor open the keyring, so this answers from what was said before and nothing else.
//!
//! Telling a program apart costs a thread and the hash of its file, one at a time, and a property
//! can be read in a loop: so nobody is told apart when no program could be let in, and only a few
//! are at once, the rest being told no. A no here costs a client nothing but an empty value.

use sysdeck_core::keyring::prompt::Action;

use super::Access;
use crate::grants::Standing;

/// How many programs are told apart at once for a property.
pub(super) const MOST_AT_ONCE: usize = 4;

impl Access {
    /// Whether the program of `sender` may already do `action`: *this time* on this connection,
    /// or always. A keyring that is locked has nothing to say, and a program that cannot be told
    /// is a no.
    pub async fn peek(&self, sender: &str, action: Action) -> bool {
        if !self.anyone_could(sender, action) {
            return false;
        }
        let Ok(_turn) = self.peeking.try_acquire() else {
            return false;
        };
        let Ok(program) = self.peers.identify(sender).await else {
            return false;
        };
        self.allowed_this_time(sender, &program, action)
            || self.standing(&program, action) == Some(Standing::Always)
    }

    /// Whether anything said could let `sender` do `action`: a *this time* of that connection, or
    /// an *always* of any program. Neither costs telling anyone apart. A locked keyring has
    /// forgotten *this time* and cannot read its grants, so it is a no.
    fn anyone_could(&self, sender: &str, action: Action) -> bool {
        let once = self
            .once()
            .programs
            .iter()
            .any(|(said_to, _, said_for)| said_to == sender && *said_for == action);
        once || self
            .shared
            .with(|state, now| state.grants(now))
            .is_ok_and(|grants| grants.anyone_always(action))
    }
}
