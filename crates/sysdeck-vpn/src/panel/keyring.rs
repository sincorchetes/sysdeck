//! Where the password of a new VPN goes: to the keyring, or asked each time.

use super::VpnPanel;
use crate::nm::Command;

impl VpnPanel {
    /// `command` with what to do with the password of the VPN it makes: left to the keyring only
    /// if the user wants that (`K`) and the keyring is open.
    pub(super) fn keeping(&self, mut command: Command) -> Command {
        let open =
            matches!(&self.status, sysdeck_panel::Load::Ready(snapshot) if snapshot.keyring_open);
        if let Command::Import { keep, .. } = &mut command {
            *keep = self.keep && open;
        }
        command
    }
}
