//! Where a new password goes: into the keyring, or into the profile.

use super::WifiPanel;
use crate::nm::Command;

impl WifiPanel {
    /// `command` with what to do with the password it carries: kept in the keyring only if the
    /// user wants that (`K`) and the keyring is open.
    pub(super) fn keeping(&self, mut command: Command) -> Command {
        let keep = self.keep
            && self
                .snapshot()
                .is_some_and(|snapshot| snapshot.keyring_open);
        if let Command::Join {
            password: Some(_),
            keep: wanted,
            ..
        }
        | Command::JoinHidden {
            password: Some(_),
            keep: wanted,
            ..
        } = &mut command
        {
            *wanted = keep;
        }
        command
    }
}
